//! Vidéos (MP4…) avec ffmpeg.
//!
//! - **Import** : la vidéo est transcodée en une copie légère (côté ≤ 128 px,
//!   25 images/s fixes, une image clé par seconde). La bande son, s'il y en a
//!   une, est extraite à part en AAC pour le site. Pas de limite de
//!   durée : seule la taille du fichier envoyé est plafonnée (400 Mo).
//! - **Lecture** : [`VideoReader`] lit cette copie au fil de l'eau à partir de
//!   n'importe quelle frame, en boucle ; rien n'est décodé à l'avance.
//! - **Aperçu de l'appli** : petite vidéo à la taille du panneau, réglages appliqués.
//!
//! ffmpeg et ffprobe doivent être dans le PATH (ou désignés par `LED_FFMPEG` /
//! `LED_FFPROBE`).

use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
};

use crate::{
    models::{Animation, Capabilities, Frame, RenderOptions, Rgb},
    render::render_raw,
};

/// Cadence fixe des vidéos stockées (le panneau suit ~26 images/s sur le réseau).
pub const VIDEO_FPS: u32 = 25;
pub const VIDEO_FRAME_MS: u32 = 1000 / VIDEO_FPS;

/// Caractéristiques de la copie stockée d'une vidéo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoMeta {
    pub width: u32,
    pub height: u32,
    pub frame_count: u32,
    /// Bande son extraite à l'import (`{id}.audio.m4a`), jouée par le site.
    #[serde(default)]
    pub audio: bool,
}

impl VideoMeta {
    pub fn duration_ms(&self) -> u64 {
        self.frame_count as u64 * VIDEO_FRAME_MS as u64
    }
}

/// Vérifie au démarrage que ffmpeg et ffprobe répondent.
pub fn tools_available() -> Result<(), String> {
    for (env, name) in [("LED_FFMPEG", "ffmpeg"), ("LED_FFPROBE", "ffprobe")] {
        let output = tool(env, name).arg("-version").output().map_err(|e| format!("{name} introuvable : {e}"))?;
        if !output.status.success() {
            return Err(format!("{name} ne répond pas"));
        }
    }
    Ok(())
}

/// Signature MP4 / MOV : boîte `ftyp` à l'octet 4.
pub fn is_video(head: &[u8]) -> bool {
    head.len() >= 8 && &head[4..8] == b"ftyp"
}

fn tool(env: &str, default: &str) -> Command {
    let mut command = Command::new(std::env::var(env).unwrap_or_else(|_| default.into()));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW : pas de console qui s'ouvre
    }
    command
}

fn ffmpeg() -> Command {
    tool("LED_FFMPEG", "ffmpeg")
}

fn missing(e: std::io::Error) -> String {
    format!("ffmpeg introuvable ({e}) : installez ffmpeg pour importer des vidéos")
}

#[derive(Deserialize)]
struct ProbeOutput {
    #[serde(default)]
    streams: Vec<ProbeStream>,
}

#[derive(Deserialize)]
struct ProbeStream {
    width: Option<u32>,
    height: Option<u32>,
    nb_frames: Option<String>,
}

fn probe(path: &Path) -> Result<ProbeStream, String> {
    let output = tool("LED_FFPROBE", "ffprobe")
        .args(["-v", "error", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=width,height,nb_frames", "-of", "json"])
        .arg(path)
        .output()
        .map_err(missing)?;
    if !output.status.success() {
        return Err(format!("vidéo illisible : {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    let parsed: ProbeOutput = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    parsed.streams.into_iter().next().ok_or_else(|| "aucune piste vidéo".into())
}

/// Taille de la copie : côté ≤ `max_side`, dimensions paires (exigées par l'encodeur).
fn target_size(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    let scale = (max_side as f64 / width.max(height) as f64).min(1.0);
    let even = |v: f64| (((v.round() as u32) / 2) * 2).max(2);
    (even(width as f64 * scale), even(height as f64 * scale))
}

/// La source a-t-elle une piste audio ?
fn has_audio(path: &Path) -> bool {
    tool("LED_FFPROBE", "ffprobe")
        .args(["-v", "error", "-select_streams", "a:0", "-show_entries", "stream=index", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .map(|o| o.status.success() && !o.stdout.trim_ascii().is_empty())
        .unwrap_or(false)
}

/// Transcode une vidéo en sa copie légère `dst` (MP4, H.264 4:4:4).
///
/// Si la source a du son, il est extrait dans `audio_dst` (AAC stéréo) pendant
/// la même passe ffmpeg.
pub fn transcode(src: &Path, dst: &Path, audio_dst: &Path, max_side: u32) -> Result<VideoMeta, String> {
    let source = probe(src)?;
    let (sw, sh) = (source.width.unwrap_or(0), source.height.unwrap_or(0));
    if sw == 0 || sh == 0 {
        return Err("dimensions de la vidéo inconnues".into());
    }
    let (w, h) = target_size(sw, sh, max_side);
    let audio = has_audio(src);
    let mut command = ffmpeg();
    command
        .args(["-v", "error", "-nostdin", "-y", "-i"])
        .arg(src)
        .args(["-map", "0:v:0", "-an", "-sn", "-dn"])
        .args(["-vf", &format!("fps={VIDEO_FPS},scale={w}:{h}:flags=area,format=yuv444p")])
        // Image clé chaque seconde : saut rapide n'importe où dans la vidéo.
        .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "14"])
        .args(["-g", &VIDEO_FPS.to_string(), "-keyint_min", &VIDEO_FPS.to_string(), "-sc_threshold", "0"])
        .args(["-movflags", "+faststart"])
        .arg(dst);
    if audio {
        command
            .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-c:a", "aac", "-b:a", "128k", "-ac", "2"])
            .args(["-movflags", "+faststart"])
            .arg(audio_dst);
    }
    let output = command.stdin(Stdio::null()).output().map_err(missing)?;
    if !output.status.success() {
        let _ = std::fs::remove_file(dst);
        let _ = std::fs::remove_file(audio_dst);
        return Err(format!("conversion impossible : {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    let stored = probe(dst)?;
    let frame_count = stored.nb_frames.and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
    if frame_count == 0 {
        let _ = std::fs::remove_file(dst);
        let _ = std::fs::remove_file(audio_dst);
        return Err("vidéo vide".into());
    }
    Ok(VideoMeta { width: w, height: h, frame_count, audio })
}

/// Lecture d'une copie stockée, frame par frame, à partir d'une frame donnée.
/// Le processus ffmpeg est arrêté quand le lecteur est abandonné.
pub struct VideoReader {
    child: Child,
    stdout: ChildStdout,
    meta: VideoMeta,
    buffer: Vec<u8>,
}

impl VideoReader {
    /// Ouvre la copie à la frame `start_frame` (saut précis : ffmpeg décode
    /// depuis l'image clé précédente, au plus 1 s). Lecture jusqu'à la fin ;
    /// le bouclage est géré par l'appelant (voir `feed`).
    pub fn open(path: &Path, meta: VideoMeta, start_frame: u32) -> Result<Self, String> {
        let start = start_frame.min(meta.frame_count.saturating_sub(1));
        let mut child = ffmpeg()
            .args(["-v", "error", "-nostdin"])
            .args(["-ss", &format!("{:.3}", start as f64 / VIDEO_FPS as f64), "-i"])
            .arg(path)
            .args(["-an", "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(missing)?;
        let stdout = child.stdout.take().expect("stdout redirigé");
        let buffer = vec![0; (meta.width * meta.height * 3) as usize];
        Ok(Self { child, stdout, meta, buffer })
    }

    /// Frame suivante en RGB24 (`width × height × 3` octets), `None` à la fin.
    pub fn next_frame(&mut self) -> Option<&[u8]> {
        self.stdout.read_exact(&mut self.buffer).ok()?;
        Some(&self.buffer)
    }

    pub fn meta(&self) -> VideoMeta {
        self.meta
    }
}

impl Drop for VideoReader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Première frame, pour la vignette.
pub fn first_frame(path: &Path, meta: VideoMeta) -> Result<Animation, String> {
    let mut reader = VideoReader::open(path, meta, 0)?;
    let raw = reader.next_frame().ok_or("aucune image décodée")?.to_vec();
    let frame = Frame {
        width: meta.width as usize,
        height: meta.height as usize,
        pixels: raw.as_chunks::<3>().0.iter().map(|&[r, g, b]| Rgb { r, g, b }).collect(),
        duration_ms: 0,
    };
    Ok(Animation { is_animated: false, frames: vec![frame] })
}

/// Aperçu pour l'appli : la vidéo convertie à la taille du panneau (réglages
/// appliqués), encodée en MP4 lisible par le navigateur.
pub fn render_preview(path: &Path, meta: VideoMeta, options: &RenderOptions, caps: &Capabilities) -> Result<Vec<u8>, String> {
    let out: PathBuf = std::env::temp_dir().join(format!(
        "led-apercu-{}-{}.mp4",
        std::process::id(),
        chrono::Utc::now().timestamp_micros()
    ));
    let (w, h) = (caps.width as u32, caps.height as u32);
    let mut encoder = ffmpeg()
        .args(["-v", "error", "-nostdin", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24"])
        .args(["-s", &format!("{w}x{h}"), "-r", &VIDEO_FPS.to_string(), "-i", "pipe:0"])
        // yuv420p (lisible partout) exige des dimensions paires.
        .args(["-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2", "-c:v", "libx264", "-preset", "veryfast", "-crf", "16"])
        .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
        .arg(&out)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(missing)?;
    let result = (|| {
        let mut stdin = encoder.stdin.take().expect("stdin redirigé");
        let mut reader = VideoReader::open(path, meta, 0)?;
        while let Some(raw) = reader.next_frame() {
            let frame = render_raw(raw, meta.width as usize, meta.height as usize, options, caps);
            stdin.write_all(&frame.to_raw_rgb888()).map_err(|e| e.to_string())?;
        }
        drop(stdin);
        let status = encoder.wait().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("encodage de l'aperçu impossible".to_string());
        }
        std::fs::read(&out).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(&out);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taille_paire_et_signature() {
        assert_eq!(target_size(1920, 1080, 128), (128, 72));
        assert_eq!(target_size(100, 50, 128), (100, 50));
        assert_eq!(target_size(101, 51, 128), (100, 50), "dimensions paires");
        assert_eq!(target_size(1080, 1920, 128), (72, 128));
        assert!(is_video(b"\0\0\0\x20ftypisom"));
        assert!(!is_video(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(VideoMeta { width: 128, height: 72, frame_count: 50, audio: false }.duration_ms(), 2000);
    }
}

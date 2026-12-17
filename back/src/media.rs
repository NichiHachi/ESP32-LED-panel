//! Décodage des fichiers importés et encodage des aperçus / vignettes.

use image::{
    codecs::gif::{GifDecoder, GifEncoder, Repeat},
    imageops::FilterType,
    AnimationDecoder, Delay, DynamicImage, ImageFormat, RgbImage, RgbaImage,
};
use std::io::{Cursor, Read};

use crate::models::{Animation, Frame, Rgb};

/// Taille maximale décompressée acceptée pour le contenu d'un ZIP.
pub const MAX_UNCOMPRESSED_SIZE: u64 = 256 * 1024 * 1024;
/// Côté maximal des frames stockées après import (2× la largeur du panneau :
/// assez de détail pour le mode « Crop », et des rendus quasi instantanés).
pub const NORMALIZED_MAX_SIDE: u32 = 128;
/// Nombre maximal de frames conservées par animation.
pub const MAX_FRAMES: usize = 1000;
/// Mémoire maximale allouée pour décoder une image fixe.
const MAX_DECODE_ALLOC: u64 = 512 * 1024 * 1024;
/// Délai par défaut d'une frame de GIF sans délai (ms).
pub const DEFAULT_FRAME_MS: u32 = 100;
/// Délai minimal d'une frame (ms), identique côté panneau et aperçu.
pub const MIN_FRAME_MS: u32 = 20;

fn frame_delay(delay_ms: u32) -> u32 {
    if delay_ms == 0 {
        DEFAULT_FRAME_MS
    } else {
        delay_ms.max(MIN_FRAME_MS)
    }
}
/// Côté maximal d'une vignette.
const THUMBNAIL_MAX: u32 = 160;

pub fn decode_image(bytes: &[u8]) -> Result<Animation, String> {
    if bytes.starts_with(b"PK\x03\x04") {
        return decode_zip(bytes);
    }
    if bytes.starts_with(b"GIF8") {
        let decoder = GifDecoder::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let frames = decoder
            .into_frames()
            .collect_frames()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|f| {
                let (num, den) = f.delay().numer_denom_ms();
                let delay = num.checked_div(den).unwrap_or(0);
                let buffer = f.into_buffer();
                Frame {
                    width: buffer.width() as usize,
                    height: buffer.height() as usize,
                    pixels: buffer.pixels().map(|p| Rgb { r: p[0], g: p[1], b: p[2] }).collect(),
                    duration_ms: frame_delay(delay),
                }
            })
            .collect::<Vec<_>>();
        if !frames.is_empty() {
            return Ok(Animation { is_animated: frames.len() > 1, frames });
        }
    }
    let image = image::load_from_memory(bytes).map_err(|e| e.to_string())?.to_rgb8();
    Ok(Animation {
        is_animated: false,
        frames: vec![frame_from_rgb(&image, 0)],
    })
}

fn decode_zip(bytes: &[u8]) -> Result<Animation, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut total = 0u64;
    let mut frames = Vec::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        if file.is_dir() || file.size() == 0 || total + file.size() > MAX_UNCOMPRESSED_SIZE {
            continue;
        }
        total += file.size();
        let mut content = Vec::new();
        file.read_to_end(&mut content).map_err(|e| e.to_string())?;
        if let Ok(animation) = decode_image(&content) {
            frames.extend(animation.frames.into_iter().map(|mut f| {
                f.duration_ms = frame_delay(f.duration_ms);
                f
            }));
        }
    }
    if frames.is_empty() {
        Err("Impossible de décoder le fichier ou le contenu du ZIP.".into())
    } else {
        Ok(Animation { is_animated: frames.len() > 1, frames })
    }
}

/// Décodage à l'import : chaque frame est réduite au vol (côté ≤ `max_side`),
/// sans jamais garder l'animation complète en pleine résolution en mémoire.
pub fn decode_normalized(bytes: &[u8], max_side: u32) -> Result<Animation, String> {
    if bytes.starts_with(b"PK") {
        let animation = decode_zip(bytes)?;
        let frames = animation.frames.into_iter().take(MAX_FRAMES).map(|f| shrink_frame(f, max_side)).collect::<Vec<_>>();
        return Ok(Animation { is_animated: frames.len() > 1, frames });
    }
    if bytes.starts_with(b"GIF8") {
        let decoder = GifDecoder::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let mut frames = Vec::new();
        for frame in decoder.into_frames().take(MAX_FRAMES) {
            let frame = frame.map_err(|e| e.to_string())?;
            let (num, den) = frame.delay().numer_denom_ms();
            let delay = num.checked_div(den).unwrap_or(0);
            let rgb = DynamicImage::ImageRgba8(frame.into_buffer()).to_rgb8();
            frames.push(frame_from_rgb(&shrink(rgb, max_side), frame_delay(delay)));
        }
        if frames.is_empty() {
            return Err("GIF sans image".into());
        }
        return Ok(Animation { is_animated: frames.len() > 1, frames });
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| e.to_string())?.to_rgb8();
    Ok(Animation { is_animated: false, frames: vec![frame_from_rgb(&shrink(image, max_side), 0)] })
}

fn shrink(image: RgbImage, max_side: u32) -> RgbImage {
    let (w, h) = image.dimensions();
    if w <= max_side && h <= max_side {
        return image;
    }
    let scale = max_side as f32 / w.max(h) as f32;
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    image::imageops::resize(&image, nw, nh, FilterType::Triangle)
}

fn shrink_frame(frame: Frame, max_side: u32) -> Frame {
    let duration = frame.duration_ms;
    frame_from_rgb(&shrink(to_rgb_image(&frame), max_side), duration)
}

fn frame_from_rgb(image: &RgbImage, duration_ms: u32) -> Frame {
    Frame {
        width: image.width() as usize,
        height: image.height() as usize,
        pixels: image.pixels().map(|p| Rgb { r: p[0], g: p[1], b: p[2] }).collect(),
        duration_ms,
    }
}

fn to_rgb_image(frame: &Frame) -> RgbImage {
    let raw: Vec<u8> = frame.pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    RgbImage::from_raw(frame.width as u32, frame.height as u32, raw).expect("taille de frame cohérente")
}

pub fn encode_png(frame: &Frame) -> Result<Vec<u8>, String> {
    let mut output = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(to_rgb_image(frame))
        .write_to(&mut output, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(output.into_inner())
}

/// GIF animé en boucle (aperçu d'une animation convertie).
pub fn encode_gif(frames: &[Frame]) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    {
        // Quantification plus rapide pour les longues animations (vidéos).
        let speed = if frames.len() > 300 { 20 } else { 10 };
        let mut encoder = GifEncoder::new_with_speed(&mut output, speed);
        encoder.set_repeat(Repeat::Infinite).map_err(|e| e.to_string())?;
        for frame in frames {
            let rgba: RgbaImage = DynamicImage::ImageRgb8(to_rgb_image(frame)).to_rgba8();
            let delay = Delay::from_numer_denom_ms(frame.duration_ms.max(MIN_FRAME_MS), 1);
            encoder
                .encode_frame(image::Frame::from_parts(rgba, 0, 0, delay))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(output)
}

/// Vignette PNG de la première frame, côté maximal de 160 px.
pub fn thumbnail(animation: &Animation) -> Result<Vec<u8>, String> {
    let first = animation.frames.first().ok_or("média vide")?;
    let mut image = DynamicImage::ImageRgb8(to_rgb_image(first));
    if image.width() > THUMBNAIL_MAX || image.height() > THUMBNAIL_MAX {
        image = image.resize(THUMBNAIL_MAX, THUMBNAIL_MAX, FilterType::Triangle);
    }
    let mut output = Cursor::new(Vec::new());
    image.write_to(&mut output, ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(output.into_inner())
}

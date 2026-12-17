//! Import et suppression de médias dans la galerie.

use chrono::Utc;
use std::{
    fs,
    io::Read,
    path::PathBuf,
};
use tracing::{info, warn};

use crate::{
    actions::{schedule_render, ApiError},
    media::{decode_normalized, encode_gif, encode_png, thumbnail, NORMALIZED_MAX_SIDE},
    models::{EventKind, Media, Who},
    state::App,
    video::{first_frame, is_video, transcode, VideoMeta},
};

/// Taille maximale d'un fichier importé (400 Mo, comme annoncé dans l'appli).
/// Le fichier est reçu sur disque puis normalisé : sa taille n'influe ni sur la
/// mémoire du serveur ni sur les rendus.
pub const MAX_FILE_SIZE: u64 = 400 * 1024 * 1024;

/// Fichier reçu, stocké temporairement sur disque (supprimé à la fin de l'import,
/// même en cas d'erreur).
pub struct UploadedFile {
    pub name: String,
    pub path: PathBuf,
}

impl Drop for UploadedFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Contenu stocké : image/GIF encodé en mémoire, ou copie vidéo déjà écrite.
enum Stored {
    Bytes(Vec<u8>),
    /// Fichier temporaire (copie vidéo), déplacé dans la galerie puis effacé s'il reste.
    File(PathBuf),
}

impl Drop for Stored {
    fn drop(&mut self) {
        if let Stored::File(path) = self {
            let _ = fs::remove_file(path);
        }
    }
}

struct Prepared {
    name: String,
    stored: Stored,
    extension: &'static str,
    animated: bool,
    frame_count: u32,
    thumbnail: Vec<u8>,
    video: Option<VideoMeta>,
    /// Bande son extraite (vidéo avec son uniquement).
    audio: Option<Stored>,
}

/// Vidéo : copie légère (128 px, 25 images/s, image clé par seconde), sans
/// limite de durée ; elle sera lue au fil de l'eau.
fn prepare_video(file: &UploadedFile) -> Result<Prepared, String> {
    let proxy = file.path.with_extension("copie.mp4");
    let audio_path = file.path.with_extension("son.m4a");
    let meta = transcode(&file.path, &proxy, &audio_path, NORMALIZED_MAX_SIDE);
    // Créé avant le `?` : le fichier son est effacé même si la conversion échoue.
    let audio = Stored::File(audio_path);
    let meta = meta?;
    let stored = Stored::File(proxy);
    let Stored::File(path) = &stored else { unreachable!() };
    let thumbnail = thumbnail(&first_frame(path, meta)?)?;
    info!(name = %file.name, frames = meta.frame_count, w = meta.width, h = meta.height, audio = meta.audio, "Vidéo convertie");
    Ok(Prepared {
        name: file.name.clone(),
        stored,
        extension: "mp4",
        animated: meta.frame_count > 1,
        frame_count: meta.frame_count,
        thumbnail,
        video: Some(meta),
        audio: meta.audio.then_some(audio),
    })
}

/// Image, GIF ou ZIP : frames réduites puis stockées en PNG ou GIF.
fn prepare_image(file: &UploadedFile) -> Result<Prepared, String> {
    let bytes = fs::read(&file.path).map_err(|e| e.to_string())?;
    let animation = decode_normalized(&bytes, NORMALIZED_MAX_SIDE)?;
    let thumbnail = thumbnail(&animation)?;
    let (bytes, extension) = if animation.is_animated {
        (encode_gif(&animation.frames)?, "gif")
    } else {
        (encode_png(&animation.frames[0])?, "png")
    };
    info!(name = %file.name, frames = animation.frames.len(), "Média décodé");
    Ok(Prepared {
        name: file.name.clone(),
        stored: Stored::Bytes(bytes),
        extension,
        animated: animation.is_animated,
        frame_count: animation.frames.len() as u32,
        thumbnail,
        video: None,
        audio: None,
    })
}

/// Prépare un fichier reçu : vidéo (signature ou extension), sinon image, avec
/// un dernier essai vidéo si l'image est illisible.
fn prepare(file: &UploadedFile) -> Result<Prepared, String> {
    let size = fs::metadata(&file.path).map_err(|e| e.to_string())?.len();
    if size > MAX_FILE_SIZE {
        return Err(format!("{} dépasse 400 Mo", file.name));
    }
    let mut head = [0u8; 16];
    let read = fs::File::open(&file.path).and_then(|mut f| f.read(&mut head)).map_err(|e| e.to_string())?;
    // Vidéo reconnue à sa signature OU à son extension (certains MP4/MOV ne
    // commencent pas par la boîte « ftyp »).
    let looks_like_video = is_video(&head[..read]) || has_video_extension(&file.name);
    let prepared = if looks_like_video {
        prepare_video(file)
    } else {
        prepare_image(file).or_else(|image_error| {
            prepare_video(file).map_err(|video_error| format!("format non reconnu ({image_error} ; vidéo : {video_error})"))
        })
    };
    prepared.map_err(|e| {
        warn!(name = %file.name, size, error = %e, "Import refusé");
        format!("{} : {e}", file.name)
    })
}

fn has_video_extension(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".mp4", ".m4v", ".mov", ".webm", ".mkv", ".avi"].iter().any(|ext| lower.ends_with(ext))
}

fn sanitize_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    if base.is_empty() {
        "image".into()
    } else {
        base.chars().take(120).collect()
    }
}

/// `POST /api/media` : décode, crée la vignette, stocke et ajoute à la galerie.
pub async fn import(app: &App, files: Vec<UploadedFile>, who: &Who) -> Result<Vec<Media>, ApiError> {
    if files.is_empty() {
        return Err(ApiError::bad_request("Aucun fichier reçu (champ « image »)."));
    }
    // Les fichiers temporaires sont supprimés à la fin de la tâche (Drop).
    let prepared = tokio::task::spawn_blocking(move || files.iter().map(prepare).collect::<Result<Vec<_>, _>>())
        .await
        .map_err(|e| ApiError(axum::http::StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(ApiError::bad_request)?;

    let mut st = app.lock();
    let st = &mut *st;
    let mut added = Vec::with_capacity(prepared.len());
    for item in prepared {
        let mut id = format!("m{}", Utc::now().timestamp_micros());
        while st.gallery.get(&id).is_some() {
            id.push('x');
        }
        let media = Media {
            file: format!("{id}.{}", item.extension),
            id,
            name: sanitize_name(&item.name),
            animated: item.animated,
            frame_count: item.frame_count,
            created_at: Utc::now(),
            video: item.video,
        };
        let target = st.gallery.file_path(&media);
        let written = match &item.stored {
            Stored::Bytes(bytes) => fs::write(&target, bytes),
            // Même volume (data/media) : un simple renommage, sans recopie.
            Stored::File(path) => fs::rename(path, &target).or_else(|_| fs::copy(path, &target).map(|_| ())),
        }
        .and_then(|_| fs::write(st.gallery.thumbnail_path(&media.id), &item.thumbnail))
        .and_then(|_| match &item.audio {
            Some(Stored::File(path)) => {
                let target = st.gallery.audio_path(&media.id);
                fs::rename(path, &target).or_else(|_| fs::copy(path, &target).map(|_| ()))
            }
            _ => Ok(()),
        });
        if let Err(e) = written {
            return Err(ApiError(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                format!("Écriture impossible dans {} : {e}", st.gallery.dir().display()),
            ));
        }
        info!(id = %media.id, name = %media.name, frames = media.frame_count, "Média importé");
        st.preview_cache.clear();
        let plural = if media.frame_count > 1 { "s" } else { "" };
        let message = format!("Import de {} ({} image{plural})", media.name, media.frame_count);
        app.journal(st, who, EventKind::Action, message, None);
        st.gallery.items.push(media.clone());
        added.push(media);
    }
    st.gallery.save();

    // Premier média de la galerie : on l'affiche directement.
    let first_id = added.first().map(|m| m.id.clone());
    if let (Some(display), Some(id)) = (st.display.as_mut(), first_id) {
        if display.current_media.is_none() {
            display.current_media = Some(id);
            schedule_render(app, st);
            st.save();
        }
    }
    app.emit_display_state(st);
    Ok(added)
}

/// `DELETE /api/media/{id}`.
pub fn delete(app: &App, id: &str, who: &Who) -> Result<(), ApiError> {
    let mut st = app.lock();
    let st = &mut *st;
    let Some(index) = st.gallery.position(id) else {
        return Err(ApiError::not_found(format!("Média introuvable : {id}")));
    };
    let media = st.gallery.items.remove(index);
    st.preview_cache.clear();
    // Variantes bitcrush calculées à la demande : elles ne servent plus à rien.
    st.gallery.remove_bitcrush(&media.id);
    let audio = media.video.is_some_and(|v| v.audio).then(|| st.gallery.audio_path(&media.id));
    for path in [st.gallery.file_path(&media), st.gallery.thumbnail_path(&media.id)].into_iter().chain(audio) {
        if let Err(e) = fs::remove_file(&path) {
            warn!(path = %path.display(), error = %e, "Suppression de fichier impossible");
        }
    }
    st.gallery.save();
    app.journal(st, who, EventKind::Action, format!("Suppression de {}", media.name), None);

    // Le média affiché est supprimé : on passe au suivant (ou on vide l'écran).
    let replacement = st.gallery.items.get(index.min(st.gallery.items.len().saturating_sub(1))).map(|m| m.id.clone());
    if let Some(display) = st.display.as_mut() {
        if display.current_media.as_deref() == Some(id) {
            display.current_media = replacement;
            schedule_render(app, st);
            st.save();
        }
    }
    app.emit_display_state(st);
    Ok(())
}

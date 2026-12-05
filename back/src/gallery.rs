//! Import et suppression de médias dans la galerie.

use chrono::Utc;
use std::fs;
use tracing::{info, warn};

use crate::{
    actions::{schedule_render, ApiError},
    media::{decode_normalized, encode_gif, encode_png, thumbnail, NORMALIZED_MAX_SIDE},
    models::{EventKind, Media, Who},
    state::App,
};

/// Taille maximale d'un fichier importé (50 Mo, comme annoncé dans l'appli).
/// Le fichier est normalisé à l'import, donc sa taille n'influe plus sur les rendus.
pub const MAX_FILE_SIZE: usize = 50 * 1024 * 1024;

pub struct UploadedFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

struct Prepared {
    name: String,
    bytes: Vec<u8>,
    extension: &'static str,
    animated: bool,
    frame_count: u32,
    thumbnail: Vec<u8>,
}

/// Décode en réduisant les frames, puis stocke cette version compacte (PNG ou
/// GIF) : les rendus suivants ne relisent jamais l'original.
fn prepare(file: UploadedFile) -> Result<Prepared, String> {
    if file.bytes.len() > MAX_FILE_SIZE {
        return Err(format!("{} dépasse 50 Mo", file.name));
    }
    let animation = decode_normalized(&file.bytes, NORMALIZED_MAX_SIDE).map_err(|e| format!("{} : {e}", file.name))?;
    let thumbnail = thumbnail(&animation)?;
    let (bytes, extension) = if animation.is_animated {
        (encode_gif(&animation.frames)?, "gif")
    } else {
        (encode_png(&animation.frames[0])?, "png")
    };
    Ok(Prepared {
        extension,
        animated: animation.is_animated,
        frame_count: animation.frames.len() as u32,
        thumbnail,
        name: file.name,
        bytes,
    })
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
    let prepared = tokio::task::spawn_blocking(move || files.into_iter().map(prepare).collect::<Result<Vec<_>, _>>())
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
        };
        let written = fs::write(st.gallery.file_path(&media), &item.bytes)
            .and_then(|_| fs::write(st.gallery.thumbnail_path(&media.id), &item.thumbnail));
        if let Err(e) = written {
            return Err(ApiError(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                format!("Écriture impossible dans {} : {e}", st.gallery.dir().display()),
            ));
        }
        info!(id = %media.id, name = %media.name, frames = media.frame_count, "Média importé");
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
    for path in [st.gallery.file_path(&media), st.gallery.thumbnail_path(&media.id)] {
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

//! API REST `/api` et WebSocket `/ws/app` (docs/conception.md §4.5).

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, Request, State,
    },
    Extension,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{path::Path as FsPath, sync::Arc};
use tokio::io::AsyncWriteExt;
use tokio::sync::broadcast::error::RecvError;
use tracing::debug;

use crate::{
    actions::{self, ApiError},
    auth::CurrentUser,
    bitcrush,
    gallery::{self, UploadedFile, MAX_FILE_SIZE},
    media::{encode_gif, encode_png},
    models::{Capabilities, Command, RenderOptions, Who},
    render::render_file,
    state::App,
};

/// Taille maximale d'une requête d'import (plusieurs fichiers + en-têtes multipart).
const MAX_UPLOAD_BODY: u64 = 4 * MAX_FILE_SIZE;
/// Nombre maximal d'aperçus gardés en mémoire.
const PREVIEW_CACHE_SIZE: usize = 16;

type ApiResult<T> = Result<T, ApiError>;

// --- Objets ------------------------------------------------------------------

/// `GET /api/devices`
pub async fn devices(State(app): State<App>) -> Json<Value> {
    let st = app.lock();
    Json(json!({ "display": st.display_view(), "remote": st.remote }))
}

// --- Afficheur ---------------------------------------------------------------

/// `GET /api/display/options`
pub async fn get_options(State(app): State<App>) -> ApiResult<Json<RenderOptions>> {
    let st = app.lock();
    st.display.as_ref().map(|d| Json(d.options.clone())).ok_or_else(ApiError::no_display)
}

/// `PUT /api/display/options`
pub async fn put_options(
    State(app): State<App>,
    Extension(user): Extension<CurrentUser>,
    Json(options): Json<RenderOptions>,
) -> ApiResult<StatusCode> {
    actions::set_options(&app, options, &Who::app(user.0))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct BrightnessBody {
    value: f32,
}

/// `PUT /api/display/brightness` — `{"value": 0..1}`
pub async fn put_brightness(
    State(app): State<App>,
    Extension(user): Extension<CurrentUser>,
    Json(body): Json<BrightnessBody>,
) -> ApiResult<StatusCode> {
    actions::set_brightness(&app, body.value, &Who::app(user.0), None)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct PlayBody {
    media_id: String,
}

/// `POST /api/display/play`
pub async fn play(
    State(app): State<App>,
    Extension(user): Extension<CurrentUser>,
    Json(body): Json<PlayBody>,
) -> ApiResult<StatusCode> {
    actions::play(&app, &body.media_id, &Who::app(user.0))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct SeekBody {
    position_ms: u64,
}

/// `POST /api/display/seek` — `{"position_ms": …}`
pub async fn seek(State(app): State<App>, Json(body): Json<SeekBody>) -> ApiResult<StatusCode> {
    actions::seek(&app, body.position_ms)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct CommandBody {
    action: Command,
}

/// `POST /api/display/command`
pub async fn command(
    State(app): State<App>,
    Extension(user): Extension<CurrentUser>,
    Json(body): Json<CommandBody>,
) -> ApiResult<StatusCode> {
    actions::command(&app, body.action, &Who::app(user.0), None)?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Galerie -----------------------------------------------------------------

/// `GET /api/media`
pub async fn list_media(State(app): State<App>) -> Json<Value> {
    Json(json!(app.lock().gallery.items))
}

/// `POST /api/media` — multipart (champ `image`, plusieurs fichiers possibles)
/// ou corps binaire brut. Les fichiers sont écrits sur disque au fil de l'eau :
/// la mémoire du serveur ne dépend pas de leur taille (jusqu'à 400 Mo chacun).
pub async fn upload_media(
    State(app): State<App>,
    Extension(user): Extension<CurrentUser>,
    request: Request,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let upload_dir = app.lock().gallery.upload_dir();
    let files = read_upload(request, &upload_dir)
        .await
        .inspect_err(|e| tracing::warn!(status = %e.0, error = %e.1, "Réception de l'import impossible"))?;
    let added = gallery::import(&app, files, &Who::app(user.0)).await?;
    Ok((StatusCode::CREATED, Json(json!(added))))
}

fn too_large() -> ApiError {
    ApiError(StatusCode::PAYLOAD_TOO_LARGE, "Fichier trop volumineux (400 Mo maximum).".into())
}

/// Crée un fichier temporaire unique dans le dossier d'import.
async fn temp_file(dir: &FsPath, name: &str) -> ApiResult<(UploadedFile, tokio::fs::File)> {
    tokio::fs::create_dir_all(dir).await.map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let path = dir.join(format!("{}-{}", chrono::Utc::now().timestamp_micros(), std::process::id()));
    let file = tokio::fs::File::create(&path)
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok((UploadedFile { name: name.to_owned(), path }, file))
}

async fn read_upload(request: Request, dir: &FsPath) -> ApiResult<Vec<UploadedFile>> {
    let headers = request.headers().clone();
    let content_type = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    // Refus immédiat d'un envoi annoncé trop gros, avant d'en lire le moindre octet.
    let announced = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if announced.is_some_and(|len| len > MAX_UPLOAD_BODY) {
        return Err(too_large());
    }
    let body = request.into_body().into_data_stream();

    if !content_type.starts_with("multipart/form-data") {
        let (upload, mut file) = temp_file(dir, "image").await?;
        let mut written = 0u64;
        let mut body = body;
        while let Some(chunk) = body.next().await {
            let chunk = chunk.map_err(|e| ApiError::bad_request(e.to_string()))?;
            written += chunk.len() as u64;
            if written > MAX_FILE_SIZE {
                return Err(too_large());
            }
            file.write_all(&chunk).await.map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        }
        file.flush().await.map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        if written == 0 {
            return Err(ApiError::bad_request("Aucun fichier reçu."));
        }
        return Ok(vec![upload]);
    }

    let boundary = multer::parse_boundary(&content_type).map_err(|e| ApiError::bad_request(e.to_string()))?;
    let mut multipart = multer::Multipart::new(body, boundary);
    let mut files = Vec::new();
    while let Some(mut field) = multipart.next_field().await.map_err(|e| ApiError::bad_request(e.to_string()))? {
        let file_name = field.file_name().map(str::to_owned);
        if field.name() != Some("image") && file_name.is_none() {
            continue;
        }
        let (upload, mut file) = temp_file(dir, file_name.as_deref().unwrap_or("image")).await?;
        let mut written = 0u64;
        while let Some(chunk) = field.chunk().await.map_err(|e| ApiError::bad_request(e.to_string()))? {
            written += chunk.len() as u64;
            if written > MAX_FILE_SIZE {
                return Err(too_large());
            }
            file.write_all(&chunk).await.map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        }
        file.flush().await.map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        if written > 0 {
            files.push(upload);
        }
    }
    Ok(files)
}

/// `DELETE /api/media/{id}`
pub async fn delete_media(
    State(app): State<App>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    gallery::delete(&app, &id, &Who::app(user.0))?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/media/{id}/thumbnail`
pub async fn thumbnail(State(app): State<App>, Path(id): Path<String>) -> ApiResult<Response> {
    let path = {
        let st = app.lock();
        st.gallery.get(&id).ok_or_else(|| ApiError::not_found("Média introuvable"))?;
        st.gallery.thumbnail_path(&id)
    };
    let bytes = tokio::fs::read(&path).await.map_err(|_| ApiError::not_found("Vignette introuvable"))?;
    Ok(([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "max-age=86400")], bytes).into_response())
}

/// `GET /api/media/{id}/audio` — bande son d'une vidéo (AAC), jouée par le
/// site en phase avec le panneau. Requêtes `Range` acceptées (saut dans la piste).
pub async fn audio(State(app): State<App>, Path(id): Path<String>, request: Request) -> ApiResult<Response> {
    let path = {
        let st = app.lock();
        let media = st.gallery.get(&id).ok_or_else(|| ApiError::not_found("Média introuvable"))?;
        if !media.video.is_some_and(|v| v.audio) {
            return Err(ApiError::not_found("Cette vidéo n'a pas de son"));
        }
        st.gallery.audio_path(&id)
    };
    use tower::ServiceExt;
    let mut response = tower_http::services::ServeFile::new(path)
        .oneshot(request)
        .await
        .unwrap_or_else(|never| match never {});
    if response.status() == StatusCode::NOT_FOUND {
        return Err(ApiError::not_found("Bande son introuvable"));
    }
    response.headers_mut().insert(header::CONTENT_TYPE, header::HeaderValue::from_static("audio/mp4"));
    Ok(response.into_response())
}

#[derive(Deserialize)]
pub struct BitcrushQuery {
    /// Résolution conservée, 4..64 (au-delà de 24 bits : source intacte).
    #[serde(alias = "bit_depth")]
    bits: Option<u8>,
    /// Un échantillon gardé sur N, 1..32.
    downsample: Option<usize>,
}

/// `GET /api/media/{id}/bitcrush_audio?bits=8&downsample=4`
///
/// Bande son d'une vidéo dont la qualité est progressivement réduite : moins de
/// bits (quantification) et moins d'échantillons (maintien). Le résultat est un
/// WAV calculé une fois puis servi comme la piste d'origine, requêtes `Range`
/// comprises pour permettre le saut dans la piste.
pub async fn bitcrush_audio(
    State(app): State<App>,
    Path(id): Path<String>,
    Query(query): Query<BitcrushQuery>,
    request: Request,
) -> ApiResult<Response> {
    let bits = query.bits.unwrap_or(8).clamp(bitcrush::MIN_BITS, bitcrush::MAX_BITS);
    let downsample = query
        .downsample
        .unwrap_or(4)
        .clamp(bitcrush::MIN_DOWNSAMPLE, bitcrush::MAX_DOWNSAMPLE);

    let (source, target) = {
        let st = app.lock();
        let media = st.gallery.get(&id).ok_or_else(|| ApiError::not_found("Média introuvable"))?;
        if !media.video.is_some_and(|v| v.audio) {
            return Err(ApiError::not_found("Cette vidéo n'a pas de son"));
        }
        (st.gallery.audio_path(&id), st.gallery.bitcrush_path(&id, bits, downsample))
    };

    if !target.is_file() {
        let destination = target.clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            // Fichier temporaire unique : deux curseurs bougés en même temps ne
            // s'écrasent pas, et un WAV partiel n'est jamais servi.
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default();
            let tmp = destination.with_extension(format!("{}-{unique}.tmp", std::process::id()));
            if let Err(e) = bitcrush::render_m4a(&source, &tmp, bits, downsample) {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
            if std::fs::rename(&tmp, &destination).is_err() {
                // Windows refuse de remplacer un fichier existant par un renommage.
                let copied = std::fs::copy(&tmp, &destination);
                let _ = std::fs::remove_file(&tmp);
                copied.map_err(|e| format!("écriture du WAV impossible : {e}"))?;
            }
            Ok(())
        })
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;

        // Une seule variante par média : les essais de curseurs ne remplissent
        // pas le disque (un WAV stéréo de plusieurs minutes pèse vite 40 Mo).
        app.lock().gallery.prune_bitcrush(&id, &target);
    }

    use tower::ServiceExt;
    let mut response = tower_http::services::ServeFile::new(target)
        .oneshot(request)
        .await
        .unwrap_or_else(|never| match never {});
    if response.status() == StatusCode::NOT_FOUND {
        return Err(ApiError::not_found("Bande son introuvable"));
    }
    response.headers_mut().insert(header::CONTENT_TYPE, header::HeaderValue::from_static("audio/wav"));
    response.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    Ok(response.into_response())
}

/// `GET /api/media/{id}/preview` — rendu converti pour le panneau, avec ses
/// réglages : PNG pour une image fixe, GIF pour une animation, MP4 pour une vidéo.
pub async fn preview(State(app): State<App>, Path(id): Path<String>) -> ApiResult<Response> {
    let (path, options, caps, key, video) = {
        let st = app.lock();
        let media = st.gallery.get(&id).ok_or_else(|| ApiError::not_found("Média introuvable"))?;
        let (options, caps) = match &st.display {
            Some(d) => (d.options.clone(), d.caps.clone()),
            None => (
                RenderOptions::default(),
                Capabilities { width: 64, height: 32, chain_length: 1, driver: String::new(), max_fps: 0 },
            ),
        };
        let key = format!("{id}|{}|{}x{}", serde_json::to_string(&options).unwrap_or_default(), caps.width, caps.height);
        if let Some((content_type, bytes)) = st.preview_cache.get(&key) {
            return Ok(preview_response(content_type, bytes.as_ref().clone()));
        }
        (st.gallery.file_path(media), options, caps, key, media.video)
    };
    let encoded = tokio::task::spawn_blocking(move || {
        // Vidéo : petite vidéo MP4 à la taille du panneau, lue par le navigateur.
        if let Some(meta) = video {
            return crate::video::render_preview(&path, meta, &options, &caps).map(|b| ("video/mp4", b));
        }
        let frames = render_file(&path, &options, &caps)?;
        if frames.len() > 1 {
            encode_gif(&frames).map(|b| ("image/gif", b))
        } else {
            encode_png(&frames[0]).map(|b| ("image/png", b))
        }
    })
    .await
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    {
        let mut st = app.lock();
        if st.preview_cache.len() >= PREVIEW_CACHE_SIZE {
            st.preview_cache.clear();
        }
        st.preview_cache.insert(key, (encoded.0, Arc::new(encoded.1.clone())));
    }
    Ok(preview_response(encoded.0, encoded.1))
}

fn preview_response(content_type: &'static str, bytes: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "no-store")], bytes).into_response()
}

// --- Temps réel ----------------------------------------------------------------

/// `WS /ws/app` : rejoue le journal puis pousse `device_online`,
/// `device_offline`, `display_state` et `journal`.
pub async fn app_socket(ws: WebSocketUpgrade, State(app): State<App>) -> Response {
    ws.on_upgrade(move |socket| app_session(socket, app))
}

async fn app_session(mut socket: WebSocket, app: App) {
    // Abonnement et instantané pris sous le même verrou : aucun événement perdu
    // ni reçu en double.
    let (mut events, backlog) = {
        let st = app.lock();
        let backlog: Vec<String> = st
            .journal
            .iter()
            .rev()
            .map(|entry| json!({ "type": "journal", "entry": entry }).to_string())
            .collect();
        (app.subscribe(), backlog)
    };
    for message in backlog {
        if socket.send(Message::Text(message.into())).await.is_err() {
            return;
        }
    }
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Ok(text) => {
                    if socket.send(Message::Text(text.into())).await.is_err() {
                        return;
                    }
                }
                Err(RecvError::Lagged(skipped)) => debug!(skipped, "Client /ws/app en retard"),
                Err(RecvError::Closed) => return,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                Some(Ok(_)) => {}
            },
        }
    }
}

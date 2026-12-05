//! API REST `/api` et WebSocket `/ws/app` (docs/conception.md §4.5).

use axum::{
    body::to_bytes,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Request, State,
    },
    Extension,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use futures_util::stream;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::broadcast::error::RecvError;
use tracing::debug;

use crate::{
    actions::{self, ApiError},
    gallery::{self, UploadedFile, MAX_FILE_SIZE},
    media::{encode_gif, encode_png},
    auth::CurrentUser,
    models::{Capabilities, Command, RenderOptions, Who},
    render::render_file,
    state::App,
};

/// Taille maximale d'une requête d'import (plusieurs fichiers).
const MAX_UPLOAD_BODY: usize = 4 * MAX_FILE_SIZE;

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
/// ou corps binaire brut.
pub async fn upload_media(
    State(app): State<App>,
    Extension(user): Extension<CurrentUser>,
    request: Request,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let files = read_upload(request).await?;
    let added = gallery::import(&app, files, &Who::app(user.0)).await?;
    Ok((StatusCode::CREATED, Json(json!(added))))
}

async fn read_upload(request: Request) -> ApiResult<Vec<UploadedFile>> {
    let content_type = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let body = to_bytes(request.into_body(), MAX_UPLOAD_BODY)
        .await
        .map_err(|_| ApiError(StatusCode::PAYLOAD_TOO_LARGE, "Import trop volumineux.".into()))?;
    if body.is_empty() {
        return Err(ApiError::bad_request("Aucun fichier reçu."));
    }
    if !content_type.starts_with("multipart/form-data") {
        return Ok(vec![UploadedFile { name: "image".into(), bytes: body.to_vec() }]);
    }
    let boundary = multer::parse_boundary(&content_type).map_err(|e| ApiError::bad_request(e.to_string()))?;
    let mut multipart = multer::Multipart::new(stream::once(async move { Ok::<_, std::convert::Infallible>(body) }), boundary);
    let mut files = Vec::new();
    while let Some(field) = multipart.next_field().await.map_err(|e| ApiError::bad_request(e.to_string()))? {
        let file_name = field.file_name().map(str::to_owned);
        let is_file = field.name() == Some("image") || file_name.is_some();
        let bytes = field.bytes().await.map_err(|e| ApiError::bad_request(e.to_string()))?;
        if is_file && !bytes.is_empty() {
            files.push(UploadedFile { name: file_name.unwrap_or_else(|| "image".into()), bytes: bytes.to_vec() });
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

/// `GET /api/media/{id}/preview` — rendu converti pour le panneau, avec ses
/// réglages : PNG pour une image fixe, GIF animé pour une animation.
pub async fn preview(State(app): State<App>, Path(id): Path<String>) -> ApiResult<Response> {
    let (path, options, caps) = {
        let st = app.lock();
        let media = st.gallery.get(&id).ok_or_else(|| ApiError::not_found("Média introuvable"))?;
        let (options, caps) = match &st.display {
            Some(d) => (d.options.clone(), d.caps.clone()),
            None => (
                RenderOptions::default(),
                Capabilities { width: 64, height: 32, chain_length: 1, driver: String::new(), max_fps: 0 },
            ),
        };
        (st.gallery.file_path(media), options, caps)
    };
    let encoded = tokio::task::spawn_blocking(move || {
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
    Ok(([(header::CONTENT_TYPE, encoded.0), (header::CACHE_CONTROL, "no-store")], encoded.1).into_response())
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

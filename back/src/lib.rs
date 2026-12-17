pub mod actions;
pub mod api;
pub mod auth;
pub mod bitcrush;
pub mod device_ws;
pub mod discovery;
pub mod feed;
pub mod gallery;
pub mod media;
pub mod models;
pub mod processing;
pub mod render;
pub mod state;
pub mod video;

use axum::{
    middleware,
    routing::{delete, get, post, put},
    Router,
};
use std::path::Path;
use tower_http::services::{ServeDir, ServeFile};

use state::App;

/// Routes de l'API (docs/conception.md §4.4 et §4.5). Tout est protégé par
/// une session sauf le login et la connexion des objets (`/ws/device`).
pub fn router(app: App) -> Router {
    let public = Router::new()
        .route("/api/auth/status", get(auth::status))
        .route("/api/auth/setup", post(auth::setup))
        .route("/api/auth/login", post(auth::login))
        .route("/api/auth/logout", post(auth::logout))
        .route("/ws/device", get(device_ws::handler));

    let protected = Router::new()
        .route("/api/auth/me", get(auth::me))
        .route("/api/users", get(auth::list_users).post(auth::create_user))
        .route("/api/users/{username}", delete(auth::delete_user))
        .route("/api/devices", get(api::devices))
        .route("/api/display/options", get(api::get_options).put(api::put_options))
        .route("/api/display/brightness", put(api::put_brightness))
        .route("/api/display/play", post(api::play))
        .route("/api/display/command", post(api::command))
        .route("/api/display/seek", post(api::seek))
        .route("/api/media", get(api::list_media).post(api::upload_media))
        .route("/api/media/{id}", delete(api::delete_media))
        .route("/api/media/{id}/thumbnail", get(api::thumbnail))
        .route("/api/media/{id}/preview", get(api::preview))
        .route("/api/media/{id}/audio", get(api::audio))
        .route("/api/media/{id}/bitcrush_audio", get(api::bitcrush_audio))
        .route("/ws/app", get(api::app_socket))
        .route_layer(middleware::from_fn_with_state(app.clone(), auth::require_auth));

    public.merge(protected).with_state(app)
}

/// Sert aussi l'appli web compilée (`front/dist`), avec repli sur `index.html`
/// pour les routes de la SPA (/galerie, /objets).
pub fn with_front(router: Router, dist: &Path) -> Router {
    let index = dist.join("index.html");
    // `fallback` (et non `not_found_service`) : index.html est renvoyé avec un 200.
    router.fallback_service(ServeDir::new(dist).fallback(ServeFile::new(index)))
}

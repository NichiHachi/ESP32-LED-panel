//! Comptes utilisateurs et sessions de l'appli (écran de login).
//!
//! - mots de passe hachés avec Argon2 ;
//! - session = jeton aléatoire, envoyé dans un cookie `HttpOnly` (appels API,
//!   images et WebSocket `/ws/app`) ou dans un en-tête `Authorization: Bearer`
//!   (Postman, curl) ;
//! - le premier compte se crée depuis l'écran de login ; les suivants ne
//!   peuvent être créés que par un utilisateur connecté.
//!
//! Les objets (`/ws/device`) ne sont pas authentifiés : la sécurisation des
//! échanges n'est pas demandée par le sujet.

use argon2::{
    password_hash::{
        rand_core::{OsRng, RngCore},
        PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
    },
    Algorithm, Argon2, Params, Version,
};
use axum::{
    extract::{Path, Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Extension, Json,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path as FsPath, PathBuf},
};
use tracing::info;

use crate::{
    actions::ApiError,
    state::{read_json, write_json, App},
};

pub const COOKIE: &str = "led_session";
const SESSION_DAYS: i64 = 30;
const MIN_PASSWORD: usize = 6;

#[derive(Clone, Serialize, Deserialize)]
struct User {
    username: String,
    password_hash: String,
    created_at: DateTime<Utc>,
}

/// Utilisateur tel qu'exposé par l'API (jamais le hash).
#[derive(Clone, Debug, Serialize)]
pub struct UserView {
    pub username: String,
    pub created_at: DateTime<Utc>,
}

impl From<&User> for UserView {
    fn from(u: &User) -> Self {
        Self { username: u.username.clone(), created_at: u.created_at }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Session {
    username: String,
    expires_at: DateTime<Utc>,
}

/// Utilisateur connecté, ajouté à la requête par [`require_auth`].
#[derive(Clone, Debug)]
pub struct CurrentUser(pub String);

pub struct AuthStore {
    users: Vec<User>,
    sessions: HashMap<String, Session>,
    users_path: PathBuf,
    sessions_path: PathBuf,
}

impl AuthStore {
    pub fn load(data_dir: &FsPath) -> Self {
        let users_path = data_dir.join("users.json");
        let sessions_path = data_dir.join("sessions.json");
        let mut store = Self {
            users: read_json(&users_path).unwrap_or_default(),
            sessions: read_json(&sessions_path).unwrap_or_default(),
            users_path,
            sessions_path,
        };
        store.purge_expired();
        store
    }

    fn save_users(&self) {
        write_json(&self.users_path, &self.users);
    }

    fn save_sessions(&self) {
        write_json(&self.sessions_path, &self.sessions);
    }

    fn purge_expired(&mut self) {
        let now = Utc::now();
        self.sessions.retain(|_, s| s.expires_at > now);
    }

    pub fn has_users(&self) -> bool {
        !self.users.is_empty()
    }

    pub fn list(&self) -> Vec<UserView> {
        self.users.iter().map(UserView::from).collect()
    }

    fn find(&self, username: &str) -> Option<&User> {
        self.users.iter().find(|u| u.username.eq_ignore_ascii_case(username))
    }

    fn add(&mut self, username: &str, password_hash: String) -> Result<UserView, ApiError> {
        if self.find(username).is_some() {
            return Err(ApiError(StatusCode::CONFLICT, format!("L'utilisateur « {username} » existe déjà.")));
        }
        let user = User { username: username.to_owned(), password_hash, created_at: Utc::now() };
        let view = UserView::from(&user);
        self.users.push(user);
        self.save_users();
        info!(username, "Compte créé");
        Ok(view)
    }

    fn remove(&mut self, username: &str) -> Result<(), ApiError> {
        let before = self.users.len();
        self.users.retain(|u| !u.username.eq_ignore_ascii_case(username));
        if self.users.len() == before {
            return Err(ApiError::not_found(format!("Utilisateur introuvable : {username}")));
        }
        self.sessions.retain(|_, s| !s.username.eq_ignore_ascii_case(username));
        self.save_users();
        self.save_sessions();
        info!(username, "Compte supprimé");
        Ok(())
    }

    fn open_session(&mut self, username: &str) -> String {
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        self.purge_expired();
        self.sessions.insert(
            token.clone(),
            Session { username: username.to_owned(), expires_at: Utc::now() + Duration::days(SESSION_DAYS) },
        );
        self.save_sessions();
        token
    }

    /// Utilisateur associé à un jeton valide.
    pub fn user_for_token(&self, token: &str) -> Option<String> {
        self.sessions
            .get(token)
            .filter(|s| s.expires_at > Utc::now())
            .map(|s| s.username.clone())
    }

    fn close_session(&mut self, token: &str) {
        if self.sessions.remove(token).is_some() {
            self.save_sessions();
        }
    }
}

// --- Mots de passe -------------------------------------------------------------

fn hasher() -> Argon2<'static> {
    // Paramètres allégés en debug (tests rapides) ; les paramètres sont inscrits
    // dans chaque hash, la vérification reste donc compatible.
    if cfg!(debug_assertions) {
        Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(1024, 1, 1, None).expect("paramètres Argon2"))
    } else {
        Argon2::default()
    }
}

fn hash_password(password: &str) -> Result<String, ApiError> {
    let salt = SaltString::generate(&mut OsRng);
    hasher()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|parsed| hasher().verify_password(password.as_bytes(), &parsed).is_ok())
}

/// Le hachage est volontairement lent : on le fait hors du verrou et hors des
/// threads réseau.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

fn validate(username: &str, password: &str) -> Result<(), ApiError> {
    let valid_name = (3..=32).contains(&username.chars().count())
        && username.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if !valid_name {
        return Err(ApiError::bad_request(
            "Nom d'utilisateur : 3 à 32 caractères (lettres, chiffres, « _ », « - », « . »).",
        ));
    }
    if password.chars().count() < MIN_PASSWORD {
        return Err(ApiError::bad_request(format!("Mot de passe : {MIN_PASSWORD} caractères minimum.")));
    }
    Ok(())
}

// --- Jeton : cookie ou en-tête -------------------------------------------------

fn token_from(headers: &HeaderMap) -> Option<String> {
    if let Some(value) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(token) = value.strip_prefix("Bearer ") {
            return Some(token.trim().to_owned());
        }
    }
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value.to_owned())
}

fn session_cookie(token: &str) -> HeaderValue {
    let max_age = SESSION_DAYS * 24 * 3600;
    HeaderValue::from_str(&format!("{COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}"))
        .expect("cookie valide")
}

fn expired_cookie() -> HeaderValue {
    HeaderValue::from_static("led_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0")
}

/// Middleware des routes protégées : 401 sans session valide.
pub async fn require_auth(State(app): State<App>, mut request: Request, next: Next) -> Response {
    let user = token_from(request.headers()).and_then(|token| app.lock().auth.user_for_token(&token));
    match user {
        Some(username) => {
            request.extensions_mut().insert(CurrentUser(username));
            next.run(request).await
        }
        None => (StatusCode::UNAUTHORIZED, "Connexion requise.").into_response(),
    }
}

// --- Routes ----------------------------------------------------------------------

#[derive(Deserialize)]
pub struct Credentials {
    username: String,
    password: String,
}

/// `GET /api/auth/status` — public : faut-il créer le premier compte ?
pub async fn status(State(app): State<App>) -> Json<Value> {
    Json(json!({ "has_users": app.lock().auth.has_users() }))
}

fn logged_in(token: String, user: UserView, status: StatusCode) -> Response {
    let mut response = (status, Json(json!({ "token": token, "user": user }))).into_response();
    response.headers_mut().insert(header::SET_COOKIE, session_cookie(&token));
    response
}

/// `POST /api/auth/setup` — public, uniquement tant qu'aucun compte n'existe :
/// crée le premier compte et ouvre sa session.
pub async fn setup(State(app): State<App>, Json(body): Json<Credentials>) -> Result<Response, ApiError> {
    let username = body.username.trim().to_owned();
    validate(&username, &body.password)?;
    if app.lock().auth.has_users() {
        return Err(ApiError(StatusCode::FORBIDDEN, "Un compte existe déjà : connectez-vous.".into()));
    }
    let password = body.password;
    let hash = blocking(move || hash_password(&password)).await??;
    let mut st = app.lock();
    if st.auth.has_users() {
        return Err(ApiError(StatusCode::FORBIDDEN, "Un compte existe déjà : connectez-vous.".into()));
    }
    let user = st.auth.add(&username, hash)?;
    let token = st.auth.open_session(&user.username);
    Ok(logged_in(token, user, StatusCode::CREATED))
}

/// `POST /api/auth/login`
pub async fn login(State(app): State<App>, Json(body): Json<Credentials>) -> Result<Response, ApiError> {
    let found = app.lock().auth.find(body.username.trim()).cloned();
    let password = body.password;
    // On vérifie même si l'utilisateur n'existe pas : même durée de réponse.
    let hash = found.as_ref().map(|u| u.password_hash.clone()).unwrap_or_default();
    let ok = blocking(move || !hash.is_empty() && verify_password(&password, &hash)).await?;
    let Some(user) = found.filter(|_| ok) else {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "Identifiant ou mot de passe incorrect.".into()));
    };
    let token = app.lock().auth.open_session(&user.username);
    info!(username = %user.username, "Connexion");
    Ok(logged_in(token, UserView::from(&user), StatusCode::OK))
}

/// `POST /api/auth/logout` — public (sans effet sans session).
pub async fn logout(State(app): State<App>, headers: HeaderMap) -> Response {
    if let Some(token) = token_from(&headers) {
        app.lock().auth.close_session(&token);
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().insert(header::SET_COOKIE, expired_cookie());
    response
}

/// `GET /api/auth/me`
pub async fn me(State(app): State<App>, Extension(user): Extension<CurrentUser>) -> Result<Json<UserView>, ApiError> {
    let st = app.lock();
    st.auth
        .find(&user.0)
        .map(|u| Json(UserView::from(u)))
        .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "Compte supprimé.".into()))
}

/// `GET /api/users`
pub async fn list_users(State(app): State<App>) -> Json<Vec<UserView>> {
    Json(app.lock().auth.list())
}

/// `POST /api/users` — un utilisateur connecté crée un autre compte.
pub async fn create_user(
    State(app): State<App>,
    Extension(by): Extension<CurrentUser>,
    Json(body): Json<Credentials>,
) -> Result<(StatusCode, Json<UserView>), ApiError> {
    let username = body.username.trim().to_owned();
    validate(&username, &body.password)?;
    let password = body.password;
    let hash = blocking(move || hash_password(&password)).await??;
    let user = app.lock().auth.add(&username, hash)?;
    info!(by = %by.0, username = %user.username, "Compte ajouté par un utilisateur");
    Ok((StatusCode::CREATED, Json(user)))
}

/// `DELETE /api/users/{username}` — impossible de supprimer son propre compte.
pub async fn delete_user(
    State(app): State<App>,
    Extension(by): Extension<CurrentUser>,
    Path(username): Path<String>,
) -> Result<StatusCode, ApiError> {
    if username.eq_ignore_ascii_case(&by.0) {
        return Err(ApiError(StatusCode::CONFLICT, "Vous ne pouvez pas supprimer votre propre compte.".into()));
    }
    app.lock().auth.remove(&username)?;
    Ok(StatusCode::NO_CONTENT)
}

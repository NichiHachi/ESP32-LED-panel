//! Actions métier, partagées par l'API REST, la télécommande et le panneau.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use std::time::Duration;
use tracing::{debug, warn};

use crate::{
    models::{Command, EventKind, RemoteAction, RenderOptions, Who, MAX_HW_BRIGHTNESS},
    render,
    state::{App, AppState, Outgoing},
};

/// Délai de regroupement des changements de luminosité dans le journal.
const BRIGHTNESS_LOG_DELAY: Duration = Duration::from_millis(1500);

#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl ApiError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self(StatusCode::NOT_FOUND, message.into())
    }

    pub fn no_display() -> Self {
        Self(
            StatusCode::CONFLICT,
            "Aucun panneau enregistré : il doit s'être connecté au moins une fois.".into(),
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

pub type ActionResult = Result<(), ApiError>;

fn percent(hw: u8) -> u32 {
    (hw as f32 * 100.0 / MAX_HW_BRIGHTNESS as f32).round() as u32
}

fn on_off(value: bool) -> &'static str {
    if value {
        "activé"
    } else {
        "désactivé"
    }
}

fn offline_suffix(st: &AppState) -> &'static str {
    match &st.display {
        Some(d) if !d.online => " — panneau hors ligne",
        _ => "",
    }
}

/// Reconvertit le média courant et l'envoie au panneau s'il est connecté.
/// Seul le dernier rendu demandé est envoyé (compteur de génération).
pub fn schedule_render(app: &App, st: &mut AppState) {
    st.render_generation += 1;
    let generation = st.render_generation;
    let (Some(display), Some(tx)) = (st.display.as_ref(), st.display_session()) else {
        return;
    };
    let caps = display.caps.clone();
    let options = display.options.clone();
    let media = display.current_media.as_deref().and_then(|id| st.gallery.get(id));
    let media_id = media.map(|m| m.id.clone());
    let media_path = media.map(|m| st.gallery.file_path(m));

    // Vidéo : rien à convertir d'avance, le panneau la lit au fil de l'eau.
    if let (Some(meta), Some(path), Some(id)) = (media.and_then(|m| m.video), media_path.clone(), media_id.clone()) {
        let spec = crate::state::VideoSpec { path, meta, options, caps };
        tokio::spawn(async move {
            let _ = tx.send(Outgoing::Video { media: id, spec }).await;
        });
        return;
    }

    let app = app.clone();
    tokio::spawn(async move {
        let frames = match media_path {
            None => vec![render::blank(&caps)],
            Some(path) => {
                let result = tokio::task::spawn_blocking(move || render::render_file(&path, &options, &caps)).await;
                match result {
                    Ok(Ok(frames)) => render::to_raw(&frames),
                    Ok(Err(e)) => {
                        warn!(error = %e, "Conversion du média impossible");
                        return;
                    }
                    Err(e) => {
                        warn!(error = %e, "Tâche de conversion interrompue");
                        return;
                    }
                }
            }
        };
        if app.lock().render_generation != generation {
            debug!("Rendu obsolète ignoré");
            return;
        }
        let _ = tx.send(Outgoing::Frames { media: media_id, frames }).await;
    });
}

fn send_to_display(st: &AppState, message: Outgoing) {
    if let Some(tx) = st.display_session() {
        if tx.try_send(message).is_err() {
            warn!("File d'envoi du panneau pleine, message ignoré");
        }
    }
}

/// Mêmes actions que la télécommande + pause (§4.5 `POST /api/display/command`).
pub fn command(app: &App, command: Command, who: &Who, action: Option<RemoteAction>) -> ActionResult {
    let mut st = app.lock();
    let st = &mut *st;
    let Some(display) = st.display.as_mut() else {
        return Err(ApiError::no_display());
    };
    let message = match command {
        Command::Prev | Command::Next => {
            let count = st.gallery.items.len();
            if count == 0 {
                return Err(ApiError(StatusCode::CONFLICT, "La galerie est vide.".into()));
            }
            let current = display.current_media.as_deref().and_then(|id| st.gallery.position(id));
            let index = match (command, current) {
                (Command::Next, Some(i)) => (i + 1) % count,
                (Command::Prev, Some(i)) => (i + count - 1) % count,
                (Command::Next, None) => 0,
                _ => count - 1,
            };
            let media = &st.gallery.items[index];
            display.current_media = Some(media.id.clone());
            display.paused = false;
            let label = if command == Command::Next { "Suivante" } else { "Précédente" };
            format!("{label} → {} ({}/{count})", media.name, index + 1)
        }
        Command::Pause | Command::Resume => {
            display.paused = command == Command::Pause;
            let paused = display.paused;
            send_to_display(st, Outgoing::Paused(paused));
            let message = if paused { "Lecture en pause" } else { "Lecture reprise" };
            finish(app, st, who, message.into(), action, false);
            return Ok(());
        }
        Command::CycleColorMode => {
            display.options.color_mode = display.options.color_mode.next();
            format!("Mode couleur : {}", display.options.color_mode.label())
        }
        Command::ToggleFlipH => {
            display.options.flip_horizontal = !display.options.flip_horizontal;
            format!("Miroir horizontal {}", on_off(display.options.flip_horizontal))
        }
        Command::ToggleFlipV => {
            display.options.flip_vertical = !display.options.flip_vertical;
            format!("Miroir vertical {}", on_off(display.options.flip_vertical))
        }
        Command::CycleFitMode => {
            display.options.fit_mode = display.options.fit_mode.next();
            format!("Ajustement : {}", display.options.fit_mode.label())
        }
    };
    finish(app, st, who, message, action, true);
    Ok(())
}

/// Sauvegarde, journalise, diffuse l'état et (si besoin) reconvertit le média.
fn finish(app: &App, st: &mut AppState, who: &Who, message: String, action: Option<RemoteAction>, render: bool) {
    let message = format!("{message}{}", offline_suffix(st));
    app.journal(st, who, EventKind::Action, message, action);
    if render {
        schedule_render(app, st);
    }
    st.save();
    app.emit_display_state(st);
}

/// `PUT /api/display/options`.
pub fn set_options(app: &App, options: RenderOptions, who: &Who) -> ActionResult {
    options.validate().map_err(ApiError::bad_request)?;
    let mut st = app.lock();
    let st = &mut *st;
    let Some(display) = st.display.as_mut() else {
        return Err(ApiError::no_display());
    };
    let changes = describe_changes(&display.options, &options);
    if changes.is_empty() {
        return Ok(());
    }
    display.options = options;
    finish(app, st, who, changes, None, true);
    Ok(())
}

fn describe_changes(old: &RenderOptions, new: &RenderOptions) -> String {
    let mut parts = Vec::new();
    if old.color_mode != new.color_mode {
        parts.push(format!("mode couleur {}", new.color_mode.label()));
    }
    if old.fit_mode != new.fit_mode {
        parts.push(format!("ajustement {}", new.fit_mode.label()));
    }
    if old.flip_horizontal != new.flip_horizontal {
        parts.push(format!("miroir horizontal {}", on_off(new.flip_horizontal)));
    }
    if old.flip_vertical != new.flip_vertical {
        parts.push(format!("miroir vertical {}", on_off(new.flip_vertical)));
    }
    if old.rotation_deg != new.rotation_deg {
        parts.push(format!("rotation {}°", new.rotation_deg));
    }
    if old.contrast != new.contrast {
        parts.push(format!("contraste {:.1}", new.contrast));
    }
    if old.gamma != new.gamma {
        parts.push(format!("gamma {:.1}", new.gamma));
    }
    if old.background_color != new.background_color {
        let c = new.background_color;
        parts.push(format!("fond #{:02x}{:02x}{:02x}", c.r, c.g, c.b));
    }
    if parts.is_empty() {
        return String::new();
    }
    let text = parts.join(", ");
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => text,
    }
}

/// `PUT /api/display/brightness` et potentiomètre : valeur 0..1 → 0..63.
pub fn set_brightness(app: &App, value: f32, who: &Who, action: Option<RemoteAction>) -> ActionResult {
    if !value.is_finite() {
        return Err(ApiError::bad_request("value doit être un nombre entre 0 et 1"));
    }
    let hw = (value.clamp(0.0, 1.0) * MAX_HW_BRIGHTNESS as f32).round() as u8;
    let mut st = app.lock();
    let st = &mut *st;
    let Some(display) = st.display.as_mut() else {
        return Err(ApiError::no_display());
    };
    let from = display.hw_brightness;
    if from == hw {
        return Ok(());
    }
    display.hw_brightness = hw;
    send_to_display(st, Outgoing::Brightness(hw));
    st.save();
    app.emit_display_state(st);

    // Une seule entrée de journal par geste (potentiomètre tourné, curseur glissé).
    st.brightness_seq += 1;
    let seq = st.brightness_seq;
    if st.brightness_log.is_none() {
        st.brightness_log = Some(crate::state::BrightnessLog { from, who: who.clone(), action });
    }
    let app = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(BRIGHTNESS_LOG_DELAY).await;
        let mut st = app.lock();
        if st.brightness_seq != seq {
            return;
        }
        let Some(log) = st.brightness_log.take() else { return };
        let Some(to) = st.display.as_ref().map(|d| d.hw_brightness) else { return };
        if log.from != to {
            let message = format!("Luminosité {} % → {} %{}", percent(log.from), percent(to), offline_suffix(&st));
            app.journal(&mut st, &log.who, EventKind::Action, message, log.action);
        }
    });
    Ok(())
}

/// `POST /api/display/seek` : position dans l'animation affichée (barre de
/// progression). Pas d'entrée de journal : la barre en envoie plusieurs par geste.
pub fn seek(app: &App, position_ms: u64) -> ActionResult {
    let st = app.lock();
    let Some(display) = st.display.as_ref() else {
        return Err(ApiError::no_display());
    };
    if !display.online {
        return Err(ApiError(StatusCode::CONFLICT, "Panneau hors ligne.".into()));
    }
    send_to_display(&st, Outgoing::Seek(position_ms));
    Ok(())
}

/// `POST /api/display/play`.
pub fn play(app: &App, media_id: &str, who: &Who) -> ActionResult {
    let mut st = app.lock();
    let st = &mut *st;
    let Some(media) = st.gallery.get(media_id).cloned() else {
        return Err(ApiError::not_found(format!("Média introuvable : {media_id}")));
    };
    let Some(display) = st.display.as_mut() else {
        return Err(ApiError::no_display());
    };
    let was_paused = display.paused;
    display.current_media = Some(media.id.clone());
    display.paused = false;
    if was_paused {
        send_to_display(st, Outgoing::Paused(false));
    }
    let message = format!("Affichage de {}", media.name);
    finish(app, st, who, message, None, true);
    Ok(())
}

/// Message `input` d'une télécommande (§4.4).
pub fn remote_input(app: &App, remote_id: &str, action: RemoteAction, value: Option<f32>) -> ActionResult {
    {
        let mut st = app.lock();
        if let Some(remote) = st.remote.as_mut().filter(|r| r.id == remote_id) {
            remote.last_action = Some(action);
            remote.last_seen = Some(chrono::Utc::now());
        }
    }
    match Command::from_remote(action) {
        Some(cmd) => command(app, cmd, &Who::remote(), Some(action)),
        None => {
            let value = value.ok_or_else(|| ApiError::bad_request("input brightness sans value"))?;
            set_brightness(app, value, &Who::remote(), Some(action))
        }
    }
}

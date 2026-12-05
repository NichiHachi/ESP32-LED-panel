//! WebSocket `/ws/device` des objets connectés (docs/conception.md §4.4).
//!
//! Chaque objet commence par un `hello`. Le panneau reçoit ensuite des frames
//! binaires RGB888 et confirme chacune par `{"type":"ack"}` ; la télécommande
//! envoie des `input`.

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::Response,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::{
    sync::mpsc,
    time::{interval_at, sleep_until, Instant},
};
use tracing::{debug, info, warn};

use crate::{
    actions::{remote_input, schedule_render},
    models::{
        Capabilities, DeviceKind, Display, EventKind, Playback, RenderOptions, Remote, RemoteAction, Who,
        DEFAULT_HW_BRIGHTNESS,
    },
    state::{App, DeviceSession, Outgoing, RawFrame},
};

const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
const HEARTBEAT: Duration = Duration::from_secs(10);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(20);
const FRAME_ACK_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_FRAME_RETRIES: u8 = 3;

#[derive(Deserialize)]
struct Hello {
    id: String,
    kind: DeviceKind,
    fw: String,
    #[serde(default)]
    caps: Value,
}

#[derive(Deserialize)]
struct RemoteCaps {
    #[serde(default)]
    buttons: u8,
    #[serde(default)]
    pot: bool,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Incoming {
    Ack,
    Input { action: RemoteAction, value: Option<f32> },
    #[serde(other)]
    Unknown,
}

pub async fn handler(ws: WebSocketUpgrade, State(app): State<App>) -> Response {
    ws.on_upgrade(move |socket| handle(socket, app))
}

async fn handle(mut socket: WebSocket, app: App) {
    let hello = match tokio::time::timeout(HELLO_TIMEOUT, wait_hello(&mut socket)).await {
        Ok(Some(hello)) => hello,
        Ok(None) => return,
        Err(_) => {
            warn!("Objet connecté sans hello dans les {} s, fermeture", HELLO_TIMEOUT.as_secs());
            return;
        }
    };
    match hello.kind {
        DeviceKind::Display => run_display(socket, app, hello).await,
        DeviceKind::Remote => run_remote(socket, app, hello).await,
    }
}

async fn wait_hello(socket: &mut WebSocket) -> Option<Hello> {
    while let Some(Ok(message)) = socket.recv().await {
        if let Message::Text(text) = message {
            let value: Value = serde_json::from_str(&text).ok()?;
            if value.get("type").and_then(Value::as_str) == Some("hello") {
                match serde_json::from_value::<Hello>(value) {
                    Ok(hello) => return Some(hello),
                    Err(e) => {
                        warn!(error = %e, "hello invalide");
                        return None;
                    }
                }
            }
            warn!(%text, "Message reçu avant le hello, ignoré");
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Panneau
// ---------------------------------------------------------------------------

/// Enregistre le panneau, renvoie l'id de connexion, la luminosité et la pause.
fn register_display(app: &App, hello: &Hello, caps: Capabilities, tx: mpsc::Sender<Outgoing>) -> (u64, u8, bool) {
    let mut st = app.lock();
    let st = &mut *st;
    let connection_id = st.next_connection_id();
    let first_media = st.gallery.items.first().map(|m| m.id.clone());
    let display = st.display.get_or_insert_with(|| Display {
        id: hello.id.clone(),
        name: "Panneau LED".into(),
        firmware: hello.fw.clone(),
        online: false,
        last_seen: None,
        caps: caps.clone(),
        options: RenderOptions::default(),
        hw_brightness: DEFAULT_HW_BRIGHTNESS,
        current_media: first_media,
        gallery_index: None,
        paused: false,
        playback: None,
        server_time: None,
    });
    display.id = hello.id.clone();
    display.firmware = hello.fw.clone();
    display.caps = caps;
    display.online = true;
    display.last_seen = Some(Utc::now());
    let (brightness, paused) = (display.hw_brightness, display.paused);
    let id = display.id.clone();

    st.sessions.insert(id, DeviceSession { connection_id, tx: Some(tx) });
    app.journal(st, &Who::display(), EventKind::Connection, "Connecté", None);
    app.emit(json!({ "type": "device_online", "kind": "display", "device": st.display_view() }));
    schedule_render(app, st);
    st.save();
    (connection_id, brightness, paused)
}

fn unregister(app: &App, kind: DeviceKind, id: &str, connection_id: u64) {
    let mut st = app.lock();
    let st = &mut *st;
    if st.sessions.get(id).map(|s| s.connection_id) != Some(connection_id) {
        return; // une nouvelle connexion du même objet a déjà pris le relais
    }
    st.sessions.remove(id);
    let now = Some(Utc::now());
    let (source, message) = match kind {
        DeviceKind::Display => {
            if let Some(d) = st.display.as_mut() {
                d.online = false;
                d.last_seen = now;
                d.playback = None;
            }
            (Who::display(), "Déconnecté")
        }
        DeviceKind::Remote => {
            if let Some(r) = st.remote.as_mut() {
                r.online = false;
                r.last_seen = now;
            }
            (Who::remote(), "Déconnectée")
        }
    };
    app.journal(st, &source, EventKind::Connection, message, None);
    let device = match kind {
        DeviceKind::Display => json!(st.display_view()),
        DeviceKind::Remote => json!(st.remote),
    };
    app.emit(json!({ "type": "device_offline", "kind": kind, "id": id, "device": device }));
    st.save();
}

/// Frames non confirmées autorisées : l'aller-retour Wi-Fi ne ralentit plus la
/// lecture, sans jamais saturer l'ESP.
const WINDOW: usize = 2;

/// Lecture pilotée par l'horloge : la frame envoyée est toujours celle qui doit
/// être affichée maintenant (temps écoulé depuis le début, modulo la durée
/// totale). Un panneau en retard saute des frames au lieu de dériver, et l'appli
/// affiche la même frame au même moment grâce à `Playback`.
struct Player {
    frames: Vec<RawFrame>,
    /// Instant de début de chaque frame dans la boucle (ms).
    offsets: Vec<u64>,
    total_ms: u64,
    epoch: Instant,
    paused_at: Option<u64>,
    last_sent: Option<usize>,
    in_flight: usize,
    /// Début de l'attente d'un ACK (remis à zéro à chaque ACK).
    waiting_since: Option<Instant>,
    retries: u8,
    next_due: Option<Instant>,
}

impl Player {
    fn new() -> Self {
        Self {
            frames: Vec::new(),
            offsets: Vec::new(),
            total_ms: 0,
            epoch: Instant::now(),
            paused_at: None,
            last_sent: None,
            in_flight: 0,
            waiting_since: None,
            retries: 0,
            next_due: None,
        }
    }

    fn load(&mut self, frames: Vec<RawFrame>, paused: bool) {
        let mut offsets = Vec::with_capacity(frames.len());
        let mut total = 0u64;
        for frame in &frames {
            offsets.push(total);
            total += frame.delay_ms.max(1) as u64;
        }
        self.frames = frames;
        self.offsets = offsets;
        self.total_ms = total;
        self.epoch = Instant::now();
        self.paused_at = paused.then_some(0);
        self.last_sent = None;
    }

    fn elapsed_ms(&self, now: Instant) -> u64 {
        self.paused_at
            .unwrap_or_else(|| now.duration_since(self.epoch).as_millis() as u64)
    }

    /// Frame à afficher et temps restant avant la suivante (None : image fixe).
    fn frame_at(&self, elapsed: u64) -> (usize, Option<u64>) {
        if self.frames.len() <= 1 || self.total_ms == 0 {
            return (0, None);
        }
        let t = elapsed % self.total_ms;
        let index = self.offsets.partition_point(|&o| o <= t) - 1;
        let end = self.offsets.get(index + 1).copied().unwrap_or(self.total_ms);
        (index, Some(end - t))
    }

    fn schedule(&mut self, now: Instant) {
        if self.frames.is_empty() {
            self.next_due = None;
            return;
        }
        let (index, remaining) = self.frame_at(self.elapsed_ms(now));
        self.next_due = if Some(index) != self.last_sent {
            Some(now)
        } else if self.paused_at.is_some() {
            None
        } else {
            remaining.map(|ms| now + Duration::from_millis(ms))
        };
    }

    fn pause(&mut self, now: Instant) {
        if self.paused_at.is_none() {
            self.paused_at = Some(self.elapsed_ms(now));
        }
    }

    fn resume(&mut self, now: Instant) {
        if let Some(elapsed) = self.paused_at.take() {
            self.epoch = now - Duration::from_millis(elapsed);
        }
    }

    fn playback(&self) -> Playback {
        let elapsed = Instant::now().duration_since(self.epoch);
        Playback {
            started_at: Utc::now() - chrono::Duration::from_std(elapsed).unwrap_or_default(),
            paused_at_ms: self.paused_at,
        }
    }
}

async fn send_frame(socket: &mut WebSocket, player: &mut Player, index: usize) -> Result<(), axum::Error> {
    let frame = &player.frames[index];
    debug!(frame = index + 1, total = player.frames.len(), bytes = frame.bytes.len(), "Envoi de frame");
    socket.send(Message::Binary(frame.bytes.clone().into())).await?;
    player.last_sent = Some(index);
    player.in_flight += 1;
    player.waiting_since.get_or_insert_with(Instant::now);
    Ok(())
}

async fn send_json(socket: &mut WebSocket, value: Value) -> Result<(), axum::Error> {
    socket.send(Message::Text(value.to_string().into())).await
}

/// Publie l'horloge de lecture du panneau (pour synchroniser l'aperçu).
fn publish_playback(app: &App, id: &str, playback: Option<Playback>) {
    let mut st = app.lock();
    let Some(display) = st.display.as_mut().filter(|d| d.id == id) else {
        return;
    };
    display.playback = playback;
    app.emit_display_state(&st);
}

async fn run_display(mut socket: WebSocket, app: App, hello: Hello) {
    let caps = match serde_json::from_value::<Capabilities>(hello.caps.clone())
        .map_err(|e| e.to_string())
        .and_then(|c| c.validate().map(|_| c))
    {
        Ok(caps) => caps,
        Err(e) => {
            warn!(error = %e, "Capacités du panneau invalides, fermeture");
            return;
        }
    };
    info!(id = %hello.id, fw = %hello.fw, w = caps.width, h = caps.height, driver = %caps.driver, "Panneau connecté");
    let (tx, mut rx) = mpsc::channel::<Outgoing>(16);
    let (connection_id, brightness, paused) = register_display(&app, &hello, caps, tx);

    if send_json(&mut socket, json!({ "type": "welcome", "brightness": brightness })).await.is_ok() {
        display_loop(&mut socket, &mut rx, paused, &app, &hello.id).await;
    }
    info!(id = %hello.id, "Panneau déconnecté");
    unregister(&app, DeviceKind::Display, &hello.id, connection_id);
}

async fn display_loop(socket: &mut WebSocket, rx: &mut mpsc::Receiver<Outgoing>, paused: bool, app: &App, id: &str) {
    let mut player = Player::new();
    let mut paused = paused;
    let mut heartbeat = interval_at(Instant::now() + HEARTBEAT, HEARTBEAT);
    let mut ack_check = interval_at(Instant::now() + Duration::from_secs(5), Duration::from_secs(5));
    let mut last_pong = Instant::now();

    loop {
        let due = player.next_due.filter(|_| player.in_flight < WINDOW);
        tokio::select! {
            _ = heartbeat.tick() => {
                if last_pong.elapsed() > HEARTBEAT_TIMEOUT {
                    warn!("Panneau muet depuis {} s, fermeture", HEARTBEAT_TIMEOUT.as_secs());
                    return;
                }
                if let Err(e) = socket.send(Message::Ping(Vec::new().into())).await {
                    info!(error = %e, "Envoi du ping impossible");
                    return;
                }
            }

            _ = ack_check.tick() => {
                let Some(since) = player.waiting_since else { continue };
                if since.elapsed() <= FRAME_ACK_TIMEOUT {
                    continue;
                }
                if player.retries >= MAX_FRAME_RETRIES {
                    warn!("Aucun ACK après {} renvois, fermeture", MAX_FRAME_RETRIES);
                    return;
                }
                player.retries += 1;
                warn!(tentative = player.retries, "ACK absent, renvoi de la frame courante");
                player.in_flight = 0;
                player.waiting_since = None;
                player.last_sent = None;
                player.schedule(Instant::now());
            }

            _ = async { sleep_until(due.unwrap()).await }, if due.is_some() => {
                let now = Instant::now();
                let (index, _) = player.frame_at(player.elapsed_ms(now));
                if Some(index) != player.last_sent {
                    if let Err(e) = send_frame(socket, &mut player, index).await {
                        info!(error = %e, "Envoi de frame impossible");
                        return;
                    }
                }
                player.schedule(now);
            }

            outgoing = rx.recv() => {
                let Some(outgoing) = outgoing else {
                    info!("Session remplacée par une nouvelle connexion du panneau");
                    return;
                };
                match outgoing {
                    Outgoing::Frames(frames) if frames.is_empty() => {}
                    Outgoing::Frames(frames) => {
                        player.load(frames, paused);
                        player.schedule(Instant::now());
                        publish_playback(app, id, Some(player.playback()));
                    }
                    Outgoing::Brightness(value) => {
                        if send_json(socket, json!({ "type": "brightness", "value": value })).await.is_err() {
                            return;
                        }
                    }
                    Outgoing::Paused(value) => {
                        paused = value;
                        let now = Instant::now();
                        if value {
                            player.pause(now);
                        } else {
                            player.resume(now);
                        }
                        player.schedule(now);
                        if !player.frames.is_empty() {
                            publish_playback(app, id, Some(player.playback()));
                        }
                    }
                }
            }

            message = socket.recv() => {
                match message {
                    Some(Ok(Message::Text(text))) => match serde_json::from_str::<Incoming>(&text) {
                        Ok(Incoming::Ack) => {
                            player.in_flight = player.in_flight.saturating_sub(1);
                            player.retries = 0;
                            player.waiting_since = (player.in_flight > 0).then(Instant::now);
                            player.schedule(Instant::now());
                        }
                        Ok(_) | Err(_) => debug!(%text, "Message du panneau ignoré"),
                    },
                    Some(Ok(Message::Pong(_))) => last_pong = Instant::now(),
                    Some(Ok(Message::Ping(payload))) => {
                        last_pong = Instant::now();
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            return;
                        }
                    }
                    Some(Ok(Message::Close(frame))) => {
                        info!(?frame, "Fermeture demandée par l'objet");
                        return;
                    }
                    None => {
                        info!("Connexion coupée par l'objet (sans fermeture WebSocket)");
                        return;
                    }
                    Some(Err(e)) => {
                        info!(error = %e, "Erreur de lecture WebSocket");
                        return;
                    }
                    Some(Ok(_)) => {}
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Télécommande
// ---------------------------------------------------------------------------

fn register_remote(app: &App, hello: &Hello) -> u64 {
    let caps: RemoteCaps = serde_json::from_value(hello.caps.clone()).unwrap_or(RemoteCaps { buttons: 0, pot: false });
    let mut st = app.lock();
    let st = &mut *st;
    let connection_id = st.next_connection_id();
    let remote = st.remote.get_or_insert_with(|| Remote {
        id: hello.id.clone(),
        name: "Télécommande".into(),
        firmware: hello.fw.clone(),
        online: false,
        last_seen: None,
        button_count: caps.buttons,
        has_potentiometer: caps.pot,
        last_action: None,
    });
    remote.id = hello.id.clone();
    remote.firmware = hello.fw.clone();
    remote.button_count = caps.buttons;
    remote.has_potentiometer = caps.pot;
    remote.online = true;
    remote.last_seen = Some(Utc::now());
    st.sessions.insert(hello.id.clone(), DeviceSession { connection_id, tx: None });
    app.journal(st, &Who::remote(), EventKind::Connection, "Connectée", None);
    app.emit(json!({ "type": "device_online", "kind": "remote", "device": st.remote }));
    st.save();
    connection_id
}

async fn run_remote(mut socket: WebSocket, app: App, hello: Hello) {
    info!(id = %hello.id, fw = %hello.fw, "Télécommande connectée");
    let connection_id = register_remote(&app, &hello);
    let brightness = app.lock().display.as_ref().map_or(DEFAULT_HW_BRIGHTNESS, |d| d.hw_brightness);
    if send_json(&mut socket, json!({ "type": "welcome", "brightness": brightness })).await.is_ok() {
        remote_loop(&mut socket, &app, &hello.id).await;
    }
    info!(id = %hello.id, "Télécommande déconnectée");
    unregister(&app, DeviceKind::Remote, &hello.id, connection_id);
}

async fn remote_loop(socket: &mut WebSocket, app: &App, id: &str) {
    let mut heartbeat = interval_at(Instant::now() + HEARTBEAT, HEARTBEAT);
    let mut last_pong = Instant::now();
    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                if last_pong.elapsed() > HEARTBEAT_TIMEOUT
                    || socket.send(Message::Ping(Vec::new().into())).await.is_err()
                {
                    return;
                }
            }
            message = socket.recv() => {
                match message {
                    Some(Ok(Message::Text(text))) => match serde_json::from_str::<Incoming>(&text) {
                        Ok(Incoming::Input { action, value }) => {
                            if let Err(e) = remote_input(app, id, action, value) {
                                debug!(error = %e.1, "Action de la télécommande refusée");
                            }
                        }
                        _ => debug!(%text, "Message de la télécommande ignoré"),
                    },
                    Some(Ok(Message::Pong(_))) => last_pong = Instant::now(),
                    Some(Ok(Message::Ping(payload))) => {
                        last_pong = Instant::now();
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            return;
                        }
                    }
                    Some(Ok(Message::Close(frame))) => {
                        info!(?frame, "Fermeture demandée par l'objet");
                        return;
                    }
                    None => {
                        info!("Connexion coupée par l'objet (sans fermeture WebSocket)");
                        return;
                    }
                    Some(Err(e)) => {
                        info!(error = %e, "Erreur de lecture WebSocket");
                        return;
                    }
                    Some(Ok(_)) => {}
                }
            }
        }
    }
}

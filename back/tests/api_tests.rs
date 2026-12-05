//! Tests d'intégration : API REST (§4.5) et protocole `/ws/device` (§4.4), avec
//! un vrai serveur, un faux panneau et une fausse télécommande.

use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
    Router,
};
use futures_util::{SinkExt, StreamExt};
use image::{codecs::gif::GifEncoder, AnimationDecoder, Delay, ImageFormat, RgbImage, RgbaImage};
use serde_json::{json, Value};
use std::{io::Cursor, net::SocketAddr, time::Duration};
use tempfile::TempDir;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Message},
    MaybeTlsStream, WebSocketStream,
};
use tower::ServiceExt;

use esp_led_manager::{router, state::Shared};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const W: usize = 64;
const H: usize = 32;

struct Server {
    router: Router,
    addr: SocketAddr,
    /// Session du compte de test, envoyée sur toutes les requêtes protégées.
    token: Option<String>,
    _dir: TempDir,
}

async fn start() -> Server {
    start_in(tempfile::tempdir().unwrap()).await
}

async fn start_in(dir: TempDir) -> Server {
    let _ = tracing_subscriber::fmt().with_env_filter("esp_led_manager=debug").with_test_writer().try_init();
    let router = router(Shared::new(dir.path()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = router.clone();
    tokio::spawn(async move { axum::serve(listener, served).await.unwrap() });
    let mut server = Server { router, addr, token: None, _dir: dir };
    // Premier compte créé à l'installation : sa session sert pour tous les tests.
    let (status, body) = server
        .json("POST", "/api/auth/setup", Some(json!({ "username": "alex", "password": "secret123" })))
        .await;
    assert_eq!(status, StatusCode::CREATED, "création du compte de test : {body}");
    server.token = Some(body["token"].as_str().unwrap().to_owned());
    server
}

impl Server {
    async fn call(&self, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Vec<u8>, String) {
        self.call_as(self.token.as_deref(), method, uri, body).await
    }

    async fn call_as(&self, token: Option<&str>, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Vec<u8>, String) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let body = match body {
            Some(value) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let response = self.router.clone().oneshot(builder.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .map(|v| v.to_str().unwrap().to_owned())
            .unwrap_or_default();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec();
        (status, bytes, content_type)
    }

    async fn json(&self, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (status, bytes, _) = self.call(method, uri, body).await;
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn upload(&self, files: &[(&str, Vec<u8>)]) -> (StatusCode, Value) {
        let boundary = "XBOUNDARYX";
        let mut body = Vec::new();
        for (name, data) in files {
            body.extend(format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            ).bytes());
            body.extend(data);
            body.extend(b"\r\n");
        }
        body.extend(format!("--{boundary}--\r\n").bytes());
        let request = Request::builder()
            .method("POST")
            .uri("/api/media")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.token.as_deref().unwrap_or_default()))
            .header(header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
            .body(Body::from(body))
            .unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// WebSocket ; `/ws/app` est ouvert avec le cookie de session.
    async fn ws(&self, path: &str) -> Ws {
        let mut request = format!("ws://{}{path}", self.addr).into_client_request().unwrap();
        if let Some(token) = &self.token {
            request.headers_mut().insert(header::COOKIE, format!("led_session={token}").parse().unwrap());
        }
        connect_async(request).await.unwrap().0
    }

    /// Faux panneau : hello + welcome.
    async fn panel(&self) -> (Ws, Value) {
        let mut ws = self.ws("/ws/device").await;
        send(&mut ws, json!({
            "type": "hello", "id": "panel-A1B2C3", "kind": "display", "fw": "1.2.0",
            "caps": { "width": W, "height": H, "chain": 2, "driver": "SUM2030", "max_fps": 233 }
        })).await;
        let welcome = next_text(&mut ws).await;
        (ws, welcome)
    }
}

fn png(color: [u8; 3]) -> Vec<u8> {
    let img = RgbImage::from_pixel(20, 10, image::Rgb(color));
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn gif(frames: usize, delay_ms: u32) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut out);
        for i in 0..frames {
            let img = RgbaImage::from_pixel(8, 8, image::Rgba([(i * 80) as u8, 0, 0, 255]));
            encoder
                .encode_frame(image::Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(delay_ms, 1)))
                .unwrap();
        }
    }
    out
}

async fn send(ws: &mut Ws, value: Value) {
    ws.send(Message::Text(value.to_string().into())).await.unwrap();
}

/// Prochain message texte JSON (les pings sont ignorés).
async fn next_text(ws: &mut Ws) -> Value {
    loop {
        match timeout(Duration::from_secs(15), ws.next()).await.expect("message attendu").unwrap().unwrap() {
            Message::Text(text) => return serde_json::from_str(&text).unwrap(),
            Message::Binary(_) => panic!("frame binaire inattendue"),
            _ => {}
        }
    }
}

/// Prochaine frame binaire (les messages texte sont renvoyés à part).
async fn next_frame(ws: &mut Ws) -> Vec<u8> {
    loop {
        match timeout(Duration::from_secs(15), ws.next()).await.expect("frame attendue").unwrap().unwrap() {
            Message::Binary(bytes) => return bytes.to_vec(),
            Message::Text(text) => panic!("texte inattendu : {text}"),
            _ => {}
        }
    }
}

async fn ack(ws: &mut Ws) {
    send(ws, json!({ "type": "ack" })).await;
}

async fn wait_for<F: Fn(&Value) -> bool>(ws: &mut Ws, predicate: F) -> Value {
    loop {
        let value = next_text(ws).await;
        if predicate(&value) {
            return value;
        }
    }
}

// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn aucun_objet_au_demarrage() {
    let server = start().await;
    let (status, devices) = server.json("GET", "/api/devices", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(devices, json!({ "display": null, "remote": null }));
    let (status, _) = server.json("POST", "/api/display/command", Some(json!({ "action": "next" }))).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn import_vignette_et_apercu() {
    let server = start().await;
    let (status, added) = server.upload(&[("rouge.png", png([255, 0, 0])), ("anim.gif", gif(3, 120))]).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(added.as_array().unwrap().len(), 2);
    assert_eq!(added[0]["name"], "rouge.png");
    assert_eq!(added[0]["animated"], false);
    assert_eq!(added[1]["animated"], true);
    assert_eq!(added[1]["frame_count"], 3);

    let (_, list) = server.json("GET", "/api/media", None).await;
    assert_eq!(list.as_array().unwrap().len(), 2);

    let id = added[0]["id"].as_str().unwrap();
    let (status, bytes, ty) = server.call("GET", &format!("/api/media/{id}/thumbnail"), None).await;
    assert_eq!((status, ty.as_str()), (StatusCode::OK, "image/png"));
    assert!(bytes.starts_with(b"\x89PNG"));

    let (status, bytes, ty) = server.call("GET", &format!("/api/media/{id}/preview"), None).await;
    assert_eq!((status, ty.as_str()), (StatusCode::OK, "image/png"));
    let preview = image::load_from_memory(&bytes).unwrap();
    assert_eq!((preview.width(), preview.height()), (64, 32));

    let gif_id = added[1]["id"].as_str().unwrap();
    let (_, bytes, ty) = server.call("GET", &format!("/api/media/{gif_id}/preview"), None).await;
    assert_eq!(ty, "image/gif");
    assert!(bytes.starts_with(b"GIF8"));

    let (status, _) = server.upload(&[("faux.png", b"pas une image".to_vec())]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn panneau_hello_welcome_frames_et_ack() {
    let server = start().await;
    let (_, added) = server.upload(&[("vert.png", png([0, 255, 0]))]).await;
    let (mut panel, welcome) = server.panel().await;
    assert_eq!(welcome, json!({ "type": "welcome", "brightness": 48 }));

    // Premier média affiché automatiquement, à la taille annoncée.
    let frame = next_frame(&mut panel).await;
    assert_eq!(frame.len(), W * H * 3);
    assert_eq!(&frame[(W * H / 2) * 3..(W * H / 2) * 3 + 3], &[0, 255, 0]);
    ack(&mut panel).await;

    let (_, devices) = server.json("GET", "/api/devices", None).await;
    let display = &devices["display"];
    assert_eq!(display["id"], "panel-A1B2C3");
    assert_eq!(display["online"], true);
    assert_eq!(display["caps"]["width"], 64);
    assert_eq!(display["caps"]["chain_length"], 2);
    assert_eq!(display["current_media"], added[0]["id"]);
    assert_eq!(display["gallery_index"], 0);
    assert_eq!(display["hw_brightness"], 48);

    // Changer un réglage reconvertit et renvoie une frame.
    let mut options = display["options"].clone();
    options["color_mode"] = json!("GRAYSCALE");
    let (status, _) = server.json("PUT", "/api/display/options", Some(options)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let frame = next_frame(&mut panel).await;
    let px = &frame[(W * H / 2) * 3..(W * H / 2) * 3 + 3];
    assert!(px[0] == px[1] && px[1] == px[2], "pixel gris attendu, reçu {px:?}");
    ack(&mut panel).await;
    let (_, stored) = server.json("GET", "/api/display/options", None).await;
    assert_eq!(stored["color_mode"], "GRAYSCALE");

    // Luminosité matérielle : message brightness 0..63, sans frame.
    let (status, _) = server.json("PUT", "/api/display/brightness", Some(json!({ "value": 0.5 }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(next_text(&mut panel).await, json!({ "type": "brightness", "value": 32 }));

    // Options invalides refusées.
    let mut bad = stored.clone();
    bad["rotation_deg"] = json!(45);
    let (status, _) = server.json("PUT", "/api/display/options", Some(bad)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Déconnexion : le panneau passe hors ligne.
    drop(panel);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (_, devices) = server.json("GET", "/api/devices", None).await;
    assert_eq!(devices["display"]["online"], false);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn animation_respecte_les_delais_et_la_pause() {
    let server = start().await;
    server.upload(&[("anim.gif", gif(3, 200))]).await;
    let (mut panel, _) = server.panel().await;

    next_frame(&mut panel).await;
    ack(&mut panel).await;
    let start = tokio::time::Instant::now();
    next_frame(&mut panel).await;
    let elapsed = start.elapsed();
    assert!(elapsed >= Duration::from_millis(150), "frame suivante trop tôt : {elapsed:?}");

    // En pause, plus de frame après l'ACK.
    let (status, _) = server.json("POST", "/api/display/command", Some(json!({ "action": "pause" }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    ack(&mut panel).await;
    assert!(timeout(Duration::from_millis(600), panel.next()).await.is_err(), "aucune frame attendue en pause");

    server.json("POST", "/api/display/command", Some(json!({ "action": "resume" }))).await;
    assert_eq!(next_frame(&mut panel).await.len(), W * H * 3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn commandes_suivante_precedente_et_lecture() {
    let server = start().await;
    let (_, added) = server.upload(&[("a.png", png([255, 0, 0])), ("b.png", png([0, 0, 255])), ("c.png", png([0, 255, 0]))]).await;
    let (mut panel, _) = server.panel().await;
    next_frame(&mut panel).await;
    ack(&mut panel).await;

    server.json("POST", "/api/display/command", Some(json!({ "action": "next" }))).await;
    let frame = next_frame(&mut panel).await;
    assert_eq!(&frame[(W * H / 2) * 3..(W * H / 2) * 3 + 3], &[0, 0, 255]);
    ack(&mut panel).await;

    server.json("POST", "/api/display/command", Some(json!({ "action": "prev" }))).await;
    server.json("POST", "/api/display/command", Some(json!({ "action": "prev" }))).await;
    let (_, devices) = server.json("GET", "/api/devices", None).await;
    assert_eq!(devices["display"]["current_media"], added[2]["id"], "prev boucle sur le dernier");

    let (status, _) = server.json("POST", "/api/display/play", Some(json!({ "media_id": added[1]["id"] }))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.json("POST", "/api/display/play", Some(json!({ "media_id": "inconnu" }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    server.json("POST", "/api/display/command", Some(json!({ "action": "cycle_fit_mode" }))).await;
    server.json("POST", "/api/display/command", Some(json!({ "action": "toggle_flip_v" }))).await;
    let (_, options) = server.json("GET", "/api/display/options", None).await;
    assert_eq!(options["fit_mode"], "CROP");
    assert_eq!(options["flip_vertical"], true);

    // Supprimer le média affiché passe au suivant.
    let shown = added[1]["id"].as_str().unwrap();
    let (status, _) = server.json("DELETE", &format!("/api/media/{shown}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, devices) = server.json("GET", "/api/devices", None).await;
    assert_eq!(devices["display"]["current_media"], added[2]["id"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn telecommande_pilote_le_panneau_et_app_recoit_les_evenements() {
    let server = start().await;
    let (_, added) = server.upload(&[("a.png", png([255, 0, 0])), ("b.png", png([0, 0, 255]))]).await;
    let (mut panel, _) = server.panel().await;
    next_frame(&mut panel).await;
    ack(&mut panel).await;

    let mut app = server.ws("/ws/app").await;
    // Le journal est rejoué à la connexion (du plus ancien au plus récent).
    let replay = next_text(&mut app).await;
    assert_eq!(replay["type"], "journal");
    assert_eq!(replay["entry"]["message"], "Import de a.png (1 image)");

    let mut remote = server.ws("/ws/device").await;
    send(&mut remote, json!({
        "type": "hello", "id": "remote-7F3A21", "kind": "remote", "fw": "1.0.0",
        "caps": { "buttons": 6, "pot": true }
    })).await;
    assert_eq!(next_text(&mut remote).await["type"], "welcome");
    let online = wait_for(&mut app, |v| v["type"] == "device_online").await;
    assert_eq!(online["kind"], "remote");
    assert_eq!(online["device"]["button_count"], 6);

    send(&mut remote, json!({ "type": "input", "action": "next" })).await;
    let frame = next_frame(&mut panel).await;
    assert_eq!(&frame[(W * H / 2) * 3..(W * H / 2) * 3 + 3], &[0, 0, 255]);
    ack(&mut panel).await;

    let entry = wait_for(&mut app, |v| v["type"] == "journal" && v["entry"]["source"] == "remote" && v["entry"]["kind"] == "action").await;
    assert_eq!(entry["entry"]["action"], "next");
    assert_eq!(entry["entry"]["message"], "Suivante → b.png (2/2)");
    let state = wait_for(&mut app, |v| v["type"] == "display_state").await;
    assert_eq!(state["display"]["current_media"], added[1]["id"]);

    send(&mut remote, json!({ "type": "input", "action": "brightness", "value": 0.25 })).await;
    assert_eq!(next_text(&mut panel).await, json!({ "type": "brightness", "value": 16 }));

    let (_, devices) = server.json("GET", "/api/devices", None).await;
    assert_eq!(devices["remote"]["online"], true);
    assert_eq!(devices["remote"]["last_action"], "brightness");

    // Résumé de luminosité écrit dans le journal après le geste.
    let entry = wait_for(&mut app, |v| v["type"] == "journal" && v["entry"]["action"] == "brightness").await;
    assert_eq!(entry["entry"]["message"], "Luminosité 76 % → 25 %");

    drop(remote);
    let offline = wait_for(&mut app, |v| v["type"] == "device_offline").await;
    assert_eq!(offline["kind"], "remote");
    assert_eq!(offline["device"]["online"], false);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn etat_persiste_entre_deux_demarrages() {
    let server = start().await;
    server.upload(&[("a.png", png([255, 0, 0]))]).await;
    let (panel, _) = server.panel().await;
    server.json("PUT", "/api/display/brightness", Some(json!({ "value": 1.0 }))).await;
    drop(panel);
    tokio::time::sleep(Duration::from_millis(300)).await;

    // Rechargement depuis le même dossier : panneau connu (hors ligne), réglages
    // et galerie conservés.
    let reloaded = Shared::new(server._dir.path());
    let st = reloaded.lock();
    let display = st.display.as_ref().expect("panneau persisté");
    assert_eq!(display.id, "panel-A1B2C3");
    assert!(!display.online);
    assert_eq!(display.hw_brightness, 63);
    assert_eq!(st.gallery.items.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn message_avant_hello_ignore() {
    let server = start().await;
    let mut ws = server.ws("/ws/device").await;
    send(&mut ws, json!({ "type": "ack" })).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (_, devices) = server.json("GET", "/api/devices", None).await;
    assert_eq!(devices["display"], Value::Null);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn import_normalise_les_grands_medias() {
    let server = start().await;
    // Grande animation (600×400, 4 frames) : stockée réduite (côté ≤ 128 px).
    let mut big = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut big);
        for i in 0..4u8 {
            let img = RgbaImage::from_pixel(600, 400, image::Rgba([i * 60, 0, 255, 255]));
            encoder
                .encode_frame(image::Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(80, 1)))
                .unwrap();
        }
    }
    let (status, added) = server.upload(&[("grand.gif", big)]).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(added[0]["frame_count"], 4);
    assert!(added[0]["file"].as_str().unwrap().ends_with(".gif"));

    let stored = std::fs::read(server._dir.path().join("media").join(added[0]["file"].as_str().unwrap())).unwrap();
    let frames = image::codecs::gif::GifDecoder::new(Cursor::new(&stored))
        .unwrap()
        .into_frames()
        .collect_frames()
        .unwrap();
    assert_eq!(frames.len(), 4);
    let (w, h) = frames[0].buffer().dimensions();
    assert_eq!((w, h), (128, 85), "frames réduites en gardant le ratio");
    assert_eq!(frames[0].delay().numer_denom_ms(), (80, 1), "délais conservés");

    // Grande photo : stockée en PNG réduit, l'aperçu reste à la taille du panneau.
    let photo = {
        let img = RgbImage::from_pixel(3000, 2000, image::Rgb([10, 200, 30]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Jpeg).unwrap();
        out.into_inner()
    };
    let (status, added) = server.upload(&[("photo.jpg", photo)]).await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(added[0]["file"].as_str().unwrap().ends_with(".png"));
    let id = added[0]["id"].as_str().unwrap();
    let (_, bytes, _) = server.call("GET", &format!("/api/media/{id}/preview"), None).await;
    let preview = image::load_from_memory(&bytes).unwrap();
    assert_eq!((preview.width(), preview.height()), (64, 32));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn import_refuse_au_dela_de_50_mo() {
    let server = start().await;
    let (status, _) = server.upload(&[("enorme.png", vec![0u8; 50 * 1024 * 1024 + 1])]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, list) = server.json("GET", "/api/media", None).await;
    assert_eq!(list, json!([]));
}

/// Indice de frame d'après le rouge du pixel central (frames de test : rouge = i × 80).
fn frame_index(frame: &[u8]) -> usize {
    let red = frame[(W * H / 2 + W / 2) * 3] as i32;
    (0..4).min_by_key(|i| (i * 80 - red).abs()).unwrap() as usize
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lecture_pilotee_par_horloge_fenetre_et_rattrapage() {
    let server = start().await;
    server.upload(&[("anim.gif", gif(4, 150))]).await;
    let (mut panel, _) = server.panel().await;

    // Frame 0 tout de suite, frame 1 ~150 ms plus tard SANS attendre l'ACK.
    assert_eq!(frame_index(&next_frame(&mut panel).await), 0);
    let start = tokio::time::Instant::now();
    assert_eq!(frame_index(&next_frame(&mut panel).await), 1);
    assert!(start.elapsed() >= Duration::from_millis(100));

    // Fenêtre pleine (2 frames non confirmées) : plus rien sans ACK.
    assert!(timeout(Duration::from_millis(400), panel.next()).await.is_err(), "fenêtre de 2 frames dépassée");

    // Rattrapage : après les ACK, la frame envoyée est celle de l'horloge
    // (≥ 450 ms écoulées → frame 3 ou suivante), pas simplement la frame 2.
    ack(&mut panel).await;
    ack(&mut panel).await;
    let caught_up = frame_index(&next_frame(&mut panel).await);
    assert!(caught_up == 3 || caught_up == 0, "frame de l'horloge attendue, reçu {caught_up}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn horloge_de_lecture_publiee_pour_l_apercu() {
    let server = start().await;
    server.upload(&[("anim.gif", gif(3, 100))]).await;
    let mut app = server.ws("/ws/app").await;
    let (mut panel, _) = server.panel().await;
    next_frame(&mut panel).await;

    let state = wait_for(&mut app, |v| v["type"] == "display_state" && !v["display"]["playback"].is_null()).await;
    let display = &state["display"];
    let started = chrono::DateTime::parse_from_rfc3339(display["playback"]["started_at"].as_str().unwrap()).unwrap();
    let server_time = chrono::DateTime::parse_from_rfc3339(display["server_time"].as_str().unwrap()).unwrap();
    assert!(server_time >= started);
    assert!(display["playback"]["paused_at_ms"].is_null());

    server.json("POST", "/api/display/command", Some(json!({ "action": "pause" }))).await;
    let paused = wait_for(&mut app, |v| v["type"] == "display_state" && v["display"]["playback"]["paused_at_ms"].is_u64()).await;
    assert!(paused["display"]["paused"].as_bool().unwrap());

    drop(panel);
    let offline = wait_for(&mut app, |v| v["type"] == "device_offline").await;
    assert!(offline["device"]["playback"].is_null(), "plus d'horloge quand le panneau est hors ligne");
}


// ---------------------------------------------------------------------------
// Authentification
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn routes_protegees_sans_session() {
    let server = start().await;
    for (method, uri) in [
        ("GET", "/api/devices"),
        ("GET", "/api/media"),
        ("GET", "/api/users"),
        ("GET", "/api/auth/me"),
        ("POST", "/api/display/command"),
    ] {
        let (status, _, _) = server.call_as(None, method, uri, Some(json!({ "action": "next" }))).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    let (status, _, _) = server.call_as(Some("jeton-bidon"), "GET", "/api/devices", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // /ws/app refusé sans cookie, /ws/device (objets) reste ouvert.
    let refused = connect_async(format!("ws://{}/ws/app", server.addr)).await;
    assert!(refused.is_err(), "/ws/app doit exiger une session");
    let (mut panel, welcome) = server.panel().await;
    assert_eq!(welcome["type"], "welcome");
    panel.close(None).await.ok();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn installation_connexion_et_deconnexion() {
    let server = start().await;
    let (_, status) = server.json("GET", "/api/auth/status", None).await;
    assert_eq!(status, json!({ "has_users": true }));

    // Le compte initial ne peut être créé qu'une fois.
    let (code, _, _) = server
        .call_as(None, "POST", "/api/auth/setup", Some(json!({ "username": "pirate", "password": "secret123" })))
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);

    // Mauvais mot de passe / utilisateur inconnu.
    for creds in [json!({ "username": "alex", "password": "faux-mdp" }), json!({ "username": "inconnu", "password": "secret123" })] {
        let (code, _, _) = server.call_as(None, "POST", "/api/auth/login", Some(creds)).await;
        assert_eq!(code, StatusCode::UNAUTHORIZED);
    }

    // Connexion : jeton + cookie HttpOnly, le nom est insensible à la casse.
    let request = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "username": "ALEX", "password": "secret123" }).to_string()))
        .unwrap();
    let response = server.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap().to_owned();
    assert!(cookie.starts_with("led_session=") && cookie.contains("HttpOnly"), "{cookie}");
    let body: Value = serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(body["user"]["username"], "alex");
    assert!(body["user"].get("password_hash").is_none(), "le hash ne doit jamais sortir");
    let token = body["token"].as_str().unwrap().to_owned();

    // Le cookie seul suffit (comme dans le navigateur).
    let request = Request::builder()
        .uri("/api/auth/me")
        .header(header::COOKIE, format!("autre=1; led_session={token}"))
        .body(Body::empty())
        .unwrap();
    let response = server.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // Déconnexion : la session n'est plus valable.
    let (code, _, _) = server.call_as(Some(&token), "POST", "/api/auth/logout", None).await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    let (code, _, _) = server.call_as(Some(&token), "GET", "/api/auth/me", None).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn plusieurs_utilisateurs() {
    let server = start().await;
    let (code, created) = server
        .json("POST", "/api/users", Some(json!({ "username": "camille", "password": "motdepasse" })))
        .await;
    assert_eq!(code, StatusCode::CREATED);
    assert_eq!(created["username"], "camille");

    let (code, _) = server.json("POST", "/api/users", Some(json!({ "username": "Camille", "password": "motdepasse" }))).await;
    assert_eq!(code, StatusCode::CONFLICT, "nom déjà pris (casse ignorée)");
    let (code, _) = server.json("POST", "/api/users", Some(json!({ "username": "x", "password": "motdepasse" }))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "nom trop court");
    let (code, _) = server.json("POST", "/api/users", Some(json!({ "username": "dominique", "password": "123" }))).await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "mot de passe trop court");

    let (_, users) = server.json("GET", "/api/users", None).await;
    let names: Vec<&str> = users.as_array().unwrap().iter().map(|u| u["username"].as_str().unwrap()).collect();
    assert_eq!(names, ["alex", "camille"]);

    // Camille se connecte et agit : le journal garde son nom.
    let (_, login) = server
        .json("POST", "/api/auth/login", Some(json!({ "username": "camille", "password": "motdepasse" })))
        .await;
    let camille = login["token"].as_str().unwrap().to_owned();
    server.upload(&[("a.png", png([255, 0, 0]))]).await;
    let (mut panel, _) = server.panel().await;
    next_frame(&mut panel).await;
    ack(&mut panel).await;
    let mut app = server.ws("/ws/app").await;
    let (code, _, _) = server
        .call_as(Some(&camille), "POST", "/api/display/command", Some(json!({ "action": "toggle_flip_h" })))
        .await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    let entry = wait_for(&mut app, |v| v["type"] == "journal" && v["entry"]["message"] == "Miroir horizontal activé").await;
    assert_eq!(entry["entry"]["user"], "camille");
    assert_eq!(entry["entry"]["source"], "app");

    // On ne peut pas supprimer son propre compte ; supprimer Camille coupe ses sessions.
    let (code, _) = server.json("DELETE", "/api/users/alex", None).await;
    assert_eq!(code, StatusCode::CONFLICT);
    let (code, _) = server.json("DELETE", "/api/users/camille", None).await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    let (code, _, _) = server.call_as(Some(&camille), "GET", "/api/devices", None).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn comptes_et_sessions_persistent() {
    let server = start().await;
    server.json("POST", "/api/users", Some(json!({ "username": "camille", "password": "motdepasse" }))).await;
    let reloaded = router(Shared::new(server._dir.path()));
    // La session du compte de test reste valable après redémarrage.
    let request = Request::builder()
        .uri("/api/users")
        .header(header::AUTHORIZATION, format!("Bearer {}", server.token.as_deref().unwrap()))
        .body(Body::empty())
        .unwrap();
    let response = reloaded.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let users: Value = serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(users.as_array().unwrap().len(), 2);
    let raw = std::fs::read_to_string(server._dir.path().join("users.json")).unwrap();
    assert!(!raw.contains("motdepasse") && raw.contains("$argon2"), "mots de passe hachés");
}

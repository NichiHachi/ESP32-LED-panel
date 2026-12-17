use std::{net::SocketAddr, path::PathBuf};
use tracing::{info, warn};

use esp_led_manager::{discovery, router, state::Shared, with_front};

const PORT: u16 = 18080;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "esp_led_manager=info,tower_http=info".into()),
        )
        .init();

    let data_dir = PathBuf::from(std::env::var("LED_DATA_DIR").unwrap_or_else(|_| "data".into()));
    let app = Shared::new(&data_dir);
    {
        let st = app.lock();
        info!(
            dossier = %data_dir.display(),
            medias = st.gallery.items.len(),
            panneau = st.display.as_ref().map_or("aucun", |d| d.id.as_str()),
            "Données chargées"
        );
    }

    let mut routes = router(app);
    let front = PathBuf::from(std::env::var("LED_FRONT_DIR").unwrap_or_else(|_| "../front/dist".into()));
    if front.join("index.html").exists() {
        info!(dossier = %front.display(), "Appli web servie sur http://<ip-du-pc>:{PORT}");
        routes = with_front(routes, &front);
    } else {
        warn!(dossier = %front.display(), "Appli web non compilée (npm run build dans front/) : seule l'API est servie");
    }

    match esp_led_manager::video::tools_available() {
        Ok(()) => info!("ffmpeg disponible : import des vidéos MP4 activé"),
        Err(e) => warn!(error = %e, "Import des vidéos impossible : installez ffmpeg (winget install Gyan.FFmpeg) puis relancez"),
    }

    // Le démon doit rester vivant pendant toute la durée du serveur.
    let _mdns = discovery::advertise(PORT);

    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], PORT)))
        .await
        .expect("port 18080 déjà utilisé ?");
    info!("Serveur démarré sur {}", listener.local_addr().unwrap());
    axum::serve(listener, routes).await.unwrap();
}

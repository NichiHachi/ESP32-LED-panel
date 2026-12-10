//! État partagé du serveur (§4.3 `AppState`) et sa persistance dans `data/`.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};
use tokio::sync::{broadcast, mpsc};
use tracing::{error, warn};

use crate::{
    auth::AuthStore,
    models::{Display, Event, EventKind, Media, Remote, RemoteAction, Who},
};

pub const JOURNAL_LIMIT: usize = 200;

/// Frame prête à envoyer au panneau : RGB888 brut + délai d'affichage.
#[derive(Clone, Debug)]
pub struct RawFrame {
    pub bytes: Vec<u8>,
    pub delay_ms: u32,
}

/// Vidéo à lire au fil de l'eau sur un panneau (copie stockée + réglages).
#[derive(Clone, Debug)]
pub struct VideoSpec {
    pub path: PathBuf,
    pub meta: crate::video::VideoMeta,
    pub options: crate::models::RenderOptions,
    pub caps: crate::models::Capabilities,
}

/// Messages du serveur vers la session WebSocket d'un panneau. `media` permet
/// de garder la position de lecture quand seuls les réglages changent.
#[derive(Debug)]
pub enum Outgoing {
    Frames { media: Option<String>, frames: Vec<RawFrame> },
    Video { media: String, spec: VideoSpec },
    Brightness(u8),
    Paused(bool),
    /// Aller à une position de l'animation (ms depuis le début de la boucle).
    Seek(u64),
}

/// Session WebSocket d'un objet connecté (§4.3 `DeviceSession`).
pub struct DeviceSession {
    pub connection_id: u64,
    /// Canal vers la boucle WebSocket (panneau uniquement).
    pub tx: Option<mpsc::Sender<Outgoing>>,
}

/// Galerie de médias (§4.3 `Gallery`), stockée dans `data/media/`.
pub struct Gallery {
    pub items: Vec<Media>,
    dir: PathBuf,
}

impl Gallery {
    fn load(dir: PathBuf) -> Self {
        if let Err(e) = fs::create_dir_all(&dir) {
            error!(path = %dir.display(), error = %e, "Impossible de créer le dossier des médias");
        }
        let items = read_json::<Vec<Media>>(&dir.join("index.json")).unwrap_or_default();
        // Restes d'imports interrompus (arrêt du serveur pendant un envoi).
        let upload_dir = dir.join(".upload");
        let _ = fs::remove_dir_all(&upload_dir);
        if let Err(e) = fs::create_dir_all(&upload_dir) {
            error!(path = %upload_dir.display(), error = %e, "Impossible de créer le dossier d'import");
        }
        Self { items, dir }
    }

    pub fn save(&self) {
        write_json(&self.dir.join("index.json"), &self.items);
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn file_path(&self, media: &Media) -> PathBuf {
        self.dir.join(&media.file)
    }

    /// Dossier des imports en cours (fichiers temporaires).
    pub fn upload_dir(&self) -> PathBuf {
        self.dir.join(".upload")
    }

    pub fn thumbnail_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.thumb.png"))
    }

    /// Bande son d'une vidéo (AAC), servie au site.
    pub fn audio_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.audio.m4a"))
    }

    /// Variante bitcrush de la bande son (WAV), calculée à la demande puis
    /// réutilisée. Le nom contient les réglages : changer un curseur produit
    /// une nouvelle variante.
    pub fn bitcrush_path(&self, id: &str, bits: u8, downsample: usize) -> PathBuf {
        self.dir.join(format!("{id}.crush.b{bits}.d{downsample}.wav"))
    }

    /// Ne garde que la variante bitcrush `keep` pour un média : les curseurs ne
    /// remplissent pas le disque au fil des essais.
    pub fn prune_bitcrush(&self, id: &str, keep: &Path) {
        let prefix = format!("{id}.crush.");
        let Ok(entries) = fs::read_dir(&self.dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            // Les fichiers `.tmp` peuvent appartenir à une génération concurrente.
            if path != keep && name.starts_with(&prefix) && !name.ends_with(".tmp") {
                let _ = fs::remove_file(path);
            }
        }
    }

    /// Supprime toutes les variantes bitcrush d'un média (média supprimé).
    pub fn remove_bitcrush(&self, id: &str) {
        let prefix = format!("{id}.crush.");
        let Ok(entries) = fs::read_dir(&self.dir) else { return };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&Media> {
        self.items.iter().find(|m| m.id == id)
    }

    pub fn position(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|m| m.id == id)
    }
}

/// Résumé de luminosité en attente d'écriture dans le journal (on regroupe les
/// mouvements continus du potentiomètre ou du curseur en une seule entrée).
pub struct BrightnessLog {
    pub from: u8,
    pub who: Who,
    pub action: Option<RemoteAction>,
}

pub struct AppState {
    pub display: Option<Display>,
    pub remote: Option<Remote>,
    pub sessions: HashMap<String, DeviceSession>,
    pub gallery: Gallery,
    pub journal: VecDeque<Event>,
    pub render_generation: u64,
    pub brightness_seq: u64,
    pub brightness_log: Option<BrightnessLog>,
    /// Comptes utilisateurs et sessions de l'appli.
    pub auth: AuthStore,
    /// Aperçus déjà encodés (clé : média + réglages + taille du panneau). Une
    /// longue vidéo met plusieurs secondes à se ré-encoder en GIF.
    pub preview_cache: HashMap<String, (&'static str, Arc<Vec<u8>>)>,
    next_connection_id: u64,
    state_path: PathBuf,
}

#[derive(Serialize, Deserialize, Default)]
struct PersistedState {
    display: Option<Display>,
    remote: Option<Remote>,
}

impl AppState {
    pub fn load(data_dir: &Path) -> Self {
        if let Err(e) = fs::create_dir_all(data_dir) {
            error!(path = %data_dir.display(), error = %e, "Impossible de créer le dossier de données");
        }
        let state_path = data_dir.join("state.json");
        let persisted = read_json::<PersistedState>(&state_path).unwrap_or_default();
        Self {
            display: persisted.display,
            remote: persisted.remote,
            sessions: HashMap::new(),
            gallery: Gallery::load(data_dir.join("media")),
            journal: VecDeque::new(),
            render_generation: 0,
            brightness_seq: 0,
            brightness_log: None,
            auth: AuthStore::load(data_dir),
            preview_cache: HashMap::new(),
            next_connection_id: 0,
            state_path,
        }
    }

    pub fn save(&self) {
        write_json(
            &self.state_path,
            &json!({ "display": self.display, "remote": self.remote }),
        );
    }

    pub fn next_connection_id(&mut self) -> u64 {
        self.next_connection_id += 1;
        self.next_connection_id
    }

    /// Vue de l'afficheur exposée par l'API (avec `gallery_index` calculé).
    pub fn display_view(&self) -> Option<Display> {
        self.display.as_ref().map(|d| {
            let mut view = d.clone();
            view.gallery_index = d.current_media.as_deref().and_then(|id| self.gallery.position(id));
            view.server_time = Some(Utc::now());
            view
        })
    }

    pub fn display_session(&self) -> Option<mpsc::Sender<Outgoing>> {
        let id = &self.display.as_ref()?.id;
        self.sessions.get(id)?.tx.clone()
    }
}

pub struct Shared {
    state: Mutex<AppState>,
    events: broadcast::Sender<String>,
}

pub type App = Arc<Shared>;

impl Shared {
    pub fn new(data_dir: &Path) -> App {
        let (events, _) = broadcast::channel(256);
        Arc::new(Self {
            state: Mutex::new(AppState::load(data_dir)),
            events,
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, AppState> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// S'abonne aux événements `/ws/app`. À appeler avec l'état verrouillé pour
    /// ne rien manquer ni recevoir en double par rapport à un instantané.
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.events.subscribe()
    }

    /// Diffuse un événement aux applis connectées (sans erreur s'il n'y en a aucune).
    pub fn emit(&self, event: Value) {
        let _ = self.events.send(event.to_string());
    }

    pub fn emit_display_state(&self, st: &AppState) {
        self.emit(json!({ "type": "display_state", "display": st.display_view() }));
    }

    /// Ajoute une entrée au journal et la diffuse.
    pub fn journal(
        &self,
        st: &mut AppState,
        who: &Who,
        kind: EventKind,
        message: impl Into<String>,
        action: Option<RemoteAction>,
    ) {
        let entry = Event {
            at: Utc::now(),
            source: who.source,
            kind,
            message: message.into(),
            action,
            user: who.user.clone(),
        };
        self.emit(json!({ "type": "journal", "entry": entry }));
        st.journal.push_front(entry);
        st.journal.truncate(JOURNAL_LIMIT);
    }
}

pub(crate) fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let contents = fs::read_to_string(path).ok()?;
    match serde_json::from_str(&contents) {
        Ok(value) => Some(value),
        Err(e) => {
            warn!(path = %path.display(), error = %e, "Fichier JSON invalide, ignoré");
            None
        }
    }
}

/// Écriture atomique : fichier temporaire puis renommage.
pub(crate) fn write_json<T: Serialize + ?Sized>(path: &Path, value: &T) {
    let tmp = path.with_extension("json.tmp");
    let result = serde_json::to_vec_pretty(value)
        .map_err(|e| e.to_string())
        .and_then(|bytes| fs::write(&tmp, bytes).map_err(|e| e.to_string()))
        .and_then(|_| fs::rename(&tmp, path).map_err(|e| e.to_string()));
    if let Err(e) = result {
        error!(path = %path.display(), error = %e, "Impossible de sauvegarder");
    }
}

//! Modèle de données (docs/conception.md §4.3).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Image
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Rgb>,
    pub duration_ms: u32,
}

#[derive(Clone, Debug)]
pub struct Animation {
    pub frames: Vec<Frame>,
    pub is_animated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FitMode {
    #[default]
    #[serde(rename = "LETTERBOX")]
    Letterbox,
    #[serde(rename = "CROP")]
    Crop,
    #[serde(rename = "STRETCH")]
    Stretch,
}

impl FitMode {
    pub fn next(self) -> Self {
        match self {
            Self::Letterbox => Self::Crop,
            Self::Crop => Self::Stretch,
            Self::Stretch => Self::Letterbox,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Letterbox => "Letterbox",
            Self::Crop => "Crop",
            Self::Stretch => "Stretch",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorMode {
    #[default]
    #[serde(rename = "RGB888")]
    Rgb888,
    #[serde(rename = "RGB565")]
    Rgb565,
    #[serde(rename = "GRAYSCALE")]
    Grayscale,
    #[serde(rename = "QUANTIZED_KMEANS")]
    QuantizedKmeans,
}

impl ColorMode {
    /// Cycle du bouton « Couleur » de la télécommande (§2.2).
    pub fn next(self) -> Self {
        match self {
            Self::Rgb888 => Self::Rgb565,
            Self::Rgb565 => Self::Grayscale,
            Self::Grayscale | Self::QuantizedKmeans => Self::Rgb888,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Rgb888 => "RGB888",
            Self::Rgb565 => "RGB565",
            Self::Grayscale => "niveaux de gris",
            Self::QuantizedKmeans => "palette réduite",
        }
    }
}

/// Options internes du pipeline de conversion (processing.rs).
#[derive(Clone, Debug)]
pub struct Options {
    pub fit_mode: FitMode,
    pub color_mode: ColorMode,
    pub background_color: Rgb,
    pub brightness: f32,
    pub contrast: f32,
    pub gamma: f32,
    pub rotation_deg: i32,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
}

/// Géométrie cible du pipeline de conversion.
#[derive(Clone, Debug)]
pub struct MatrixConfig {
    pub width: i32,
    pub height: i32,
    pub max_palette_colors: i32,
}

pub const MAX_PALETTE_COLORS: i32 = 64;

// ---------------------------------------------------------------------------
// Afficheur
// ---------------------------------------------------------------------------

/// Réglages de rendu d'un afficheur (§4.3 `RenderOptions`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderOptions {
    pub fit_mode: FitMode,
    pub color_mode: ColorMode,
    pub background_color: Rgb,
    pub contrast: f32,
    pub gamma: f32,
    pub rotation_deg: i32,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            fit_mode: FitMode::Letterbox,
            color_mode: ColorMode::Rgb888,
            background_color: Rgb::default(),
            contrast: 1.0,
            gamma: 1.0,
            rotation_deg: 0,
            flip_horizontal: false,
            flip_vertical: false,
        }
    }
}

impl RenderOptions {
    pub fn validate(&self) -> Result<(), String> {
        if !self.contrast.is_finite() || !(0.0..=4.0).contains(&self.contrast) {
            return Err("contrast doit être entre 0 et 4".into());
        }
        if !self.gamma.is_finite() || self.gamma <= 0.0 || self.gamma > 5.0 {
            return Err("gamma doit être entre 0 (exclu) et 5".into());
        }
        if ![0, 90, 180, 270].contains(&self.rotation_deg) {
            return Err("rotation_deg doit valoir 0, 90, 180 ou 270".into());
        }
        Ok(())
    }

    pub fn to_processing(&self) -> Options {
        Options {
            fit_mode: self.fit_mode,
            color_mode: self.color_mode,
            background_color: self.background_color,
            brightness: 1.0,
            contrast: self.contrast,
            gamma: self.gamma,
            rotation_deg: self.rotation_deg,
            flip_horizontal: self.flip_horizontal,
            flip_vertical: self.flip_vertical,
        }
    }
}

/// Capacités annoncées par le panneau dans son `hello` (§4.3 `Capabilities`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Capabilities {
    pub width: u16,
    pub height: u16,
    #[serde(alias = "chain")]
    pub chain_length: u8,
    pub driver: String,
    pub max_fps: u32,
}

impl Capabilities {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=256).contains(&self.width) || !(1..=256).contains(&self.height) {
            return Err("taille de matrice hors limites (1..256)".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    Display,
    Remote,
}

/// Afficheur enregistré (§4.3 `Device` + `Display`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Display {
    pub id: String,
    pub name: String,
    pub firmware: String,
    #[serde(skip_deserializing)]
    pub online: bool,
    pub last_seen: Option<DateTime<Utc>>,
    pub caps: Capabilities,
    pub options: RenderOptions,
    /// Luminosité matérielle de la dalle, 0..=63 (`setBrightness` du driver).
    pub hw_brightness: u8,
    pub current_media: Option<String>,
    /// Position de `current_media` dans la galerie (calculée).
    #[serde(skip_deserializing)]
    pub gallery_index: Option<usize>,
    pub paused: bool,
    /// Horloge de lecture de l'animation envoyée au panneau (connecté uniquement) :
    /// l'aperçu de l'appli s'en sert pour afficher la même frame au même moment.
    #[serde(skip_deserializing)]
    pub playback: Option<Playback>,
    /// Heure du serveur au moment de l'envoi, pour corriger l'écart d'horloge.
    #[serde(skip_deserializing)]
    pub server_time: Option<DateTime<Utc>>,
}

/// Horloge de lecture : la frame affichée est celle dont l'instant de début
/// (cumul des délais) correspond au temps écoulé depuis `started_at`, modulo la
/// durée totale de l'animation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Playback {
    pub started_at: DateTime<Utc>,
    /// Temps écoulé figé (ms) si la lecture est en pause.
    pub paused_at_ms: Option<u64>,
    /// Durée d'une boucle de l'animation (ms) : sert à la barre de progression.
    pub duration_ms: u64,
}

pub const MAX_HW_BRIGHTNESS: u8 = 63;
pub const DEFAULT_HW_BRIGHTNESS: u8 = 48;

/// Télécommande enregistrée (§4.3 `Device` + `Remote`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Remote {
    pub id: String,
    pub name: String,
    pub firmware: String,
    #[serde(skip_deserializing)]
    pub online: bool,
    pub last_seen: Option<DateTime<Utc>>,
    pub button_count: u8,
    pub has_potentiometer: bool,
    pub last_action: Option<RemoteAction>,
}

/// Actions de la télécommande (§4.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteAction {
    Prev,
    Next,
    Brightness,
    CycleColorMode,
    ToggleFlipH,
    ToggleFlipV,
    CycleFitMode,
}

/// Commandes de `POST /api/display/command` : actions de la télécommande + pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Prev,
    Next,
    Pause,
    Resume,
    CycleColorMode,
    ToggleFlipH,
    ToggleFlipV,
    CycleFitMode,
}

impl Command {
    pub fn from_remote(action: RemoteAction) -> Option<Self> {
        Some(match action {
            RemoteAction::Prev => Self::Prev,
            RemoteAction::Next => Self::Next,
            RemoteAction::CycleColorMode => Self::CycleColorMode,
            RemoteAction::ToggleFlipH => Self::ToggleFlipH,
            RemoteAction::ToggleFlipV => Self::ToggleFlipV,
            RemoteAction::CycleFitMode => Self::CycleFitMode,
            RemoteAction::Brightness => return None,
        })
    }
}

// ---------------------------------------------------------------------------
// Galerie et journal
// ---------------------------------------------------------------------------

/// Média de la galerie (§4.3 `Media`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Media {
    pub id: String,
    pub name: String,
    pub file: String,
    pub animated: bool,
    pub frame_count: u32,
    pub created_at: DateTime<Utc>,
    /// Vidéo : caractéristiques de la copie stockée (`file`, MP4 lu au fil de
    /// l'eau). Absent pour une image ou un GIF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<crate::video::VideoMeta>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventSource {
    Remote,
    App,
    Display,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Action,
    Connection,
}

/// Auteur d'une action : l'appli (avec l'utilisateur connecté), la
/// télécommande ou le panneau.
#[derive(Clone, Debug)]
pub struct Who {
    pub source: EventSource,
    pub user: Option<String>,
}

impl Who {
    pub fn app(user: impl Into<String>) -> Self {
        Self { source: EventSource::App, user: Some(user.into()) }
    }

    pub fn remote() -> Self {
        Self { source: EventSource::Remote, user: None }
    }

    pub fn display() -> Self {
        Self { source: EventSource::Display, user: None }
    }
}

/// Entrée du journal d'activité (§4.3 `Event`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub at: DateTime<Utc>,
    pub source: EventSource,
    pub kind: EventKind,
    pub message: String,
    /// Action de télécommande à l'origine de l'événement, s'il y en a une.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<RemoteAction>,
    /// Utilisateur de l'appli à l'origine de l'événement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
}

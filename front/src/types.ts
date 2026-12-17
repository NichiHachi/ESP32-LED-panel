// Modèle partagé avec le serveur (docs/conception.md §4.3 – §4.5).

export type FitMode = 'LETTERBOX' | 'CROP' | 'STRETCH'
export type ColorMode = 'RGB888' | 'RGB565' | 'GRAYSCALE' | 'QUANTIZED_KMEANS'
export type Rotation = 0 | 90 | 180 | 270

export interface Rgb {
  r: number
  g: number
  b: number
}

export interface RenderOptions {
  fit_mode: FitMode
  color_mode: ColorMode
  background_color: Rgb
  contrast: number
  gamma: number
  rotation_deg: Rotation
  flip_horizontal: boolean
  flip_vertical: boolean
}

export interface Capabilities {
  width: number
  height: number
  chain_length: number
  driver: string
  max_fps: number
}

/** Luminosité matérielle maximale de la dalle (`setBrightness(0..63)`). */
export const MAX_HW_BRIGHTNESS = 63

export interface DisplayState {
  id: string
  name: string
  firmware: string
  online: boolean
  last_seen: string | null
  caps: Capabilities
  options: RenderOptions
  /** Luminosité matérielle, 0..63 */
  hw_brightness: number
  current_media: string | null
  gallery_index: number | null
  paused: boolean
  /** Horloge de lecture de l'animation sur le panneau (null : panneau hors ligne). */
  playback: Playback | null
  /** Heure du serveur à l'envoi : sert à corriger l'écart d'horloge du navigateur. */
  server_time: string | null
}

export interface Playback {
  started_at: string
  /** Temps écoulé figé (ms) pendant une pause. */
  paused_at_ms: number | null
  /** Durée d'une boucle de l'animation (ms). */
  duration_ms: number
}

/** Horloge de lecture ramenée à l'heure locale du navigateur. */
export interface PlaybackClock {
  /** Date.now() locale correspondant au début de l'animation. */
  epochMs: number
  pausedAtMs: number | null
  /** Durée d'une boucle (ms), 0 si inconnue. */
  durationMs: number
}

export type RemoteAction =
  | 'prev'
  | 'next'
  | 'brightness'
  | 'cycle_color_mode'
  | 'toggle_flip_h'
  | 'toggle_flip_v'
  | 'cycle_fit_mode'

export interface RemoteState {
  id: string
  name: string
  firmware: string
  online: boolean
  last_seen: string | null
  button_count: number
  has_potentiometer: boolean
  last_action: RemoteAction | null
}

export interface Devices {
  display: DisplayState | null
  remote: RemoteState | null
}

export interface Media {
  id: string
  name: string
  file: string
  animated: boolean
  frame_count: number
  created_at: string
  /** Vidéo : copie stockée lue au fil de l'eau (absent pour une image ou un GIF). */
  video?: { width: number; height: number; frame_count: number; audio?: boolean }
}

export type EventSource = 'remote' | 'app' | 'display'

export interface JournalEntry {
  at: string
  source: EventSource
  kind: 'action' | 'connection'
  message: string
  action?: RemoteAction
  /** Utilisateur de l'appli à l'origine de l'action. */
  user?: string
}

/** Compte utilisateur de l'appli (jamais de mot de passe). */
export interface AuthUser {
  username: string
  created_at: string
}

export type DisplayCommand = Exclude<RemoteAction, 'brightness'> | 'pause' | 'resume'

/** Événements de `/ws/app` (§4.5). */
export type AppEvent =
  | { type: 'device_online'; kind: 'display'; device: DisplayState }
  | { type: 'device_online'; kind: 'remote'; device: RemoteState }
  | { type: 'device_offline'; kind: 'display'; id: string; device: DisplayState }
  | { type: 'device_offline'; kind: 'remote'; id: string; device: RemoteState }
  | { type: 'display_state'; display: DisplayState | null }
  | { type: 'journal'; entry: JournalEntry }

// Modèle partagé avec le serveur (voir docs/conception.md §4.3 – §4.5).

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

export interface DisplayCaps {
  width: number
  height: number
  chain_length: number
  driver: string
  max_fps: number
}

export interface DisplayState {
  id: string
  name: string
  online: boolean
  firmware: string
  profile: string
  ip: string | null
  rssi: number | null
  connected_since: string | null
  caps: DisplayCaps
  options: RenderOptions
  /** Luminosité matérielle, 0..1 */
  brightness: number
  current_media: string | null
  gallery_index: number
  paused: boolean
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
  online: boolean
  firmware: string
  ip: string | null
  button_count: number
  has_potentiometer: boolean
  last_action: RemoteAction | null
  last_action_at: string | null
  test_mode: boolean
}

export interface Devices {
  display: DisplayState | null
  remote: RemoteState | null
}

export interface Media {
  id: string
  name: string
  animated: boolean
  frame_count: number
  created_at: string
}

export interface PreviewFrame {
  png_base64: string
  delay_ms: number
}

export interface Preview {
  width: number
  height: number
  frames: PreviewFrame[]
}

export type JournalSource = 'remote' | 'app' | 'display'

export interface JournalEntry {
  at: string
  source: JournalSource
  kind: 'action' | 'connection'
  message: string
}

export type DisplayCommand = RemoteAction | 'pause' | 'resume'

export type AppEvent =
  | ({ type: 'state' } & Devices)
  | { type: 'journal'; entry: JournalEntry }
  | { type: 'gallery' }

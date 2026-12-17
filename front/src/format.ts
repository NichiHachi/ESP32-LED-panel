import { onBeforeUnmount, onMounted, ref } from 'vue'
import type { EventSource, Media, RemoteAction, Rgb } from './types'

/** Horloge réactive, rafraîchie à intervalle régulier. */
export function useNow(intervalMs = 1000) {
  const now = ref(Date.now())
  let timer: ReturnType<typeof setInterval> | undefined
  onMounted(() => {
    timer = setInterval(() => (now.value = Date.now()), intervalMs)
  })
  onBeforeUnmount(() => clearInterval(timer))
  return now
}

export function formatDuration(fromIso: string | null, now: number): string {
  if (!fromIso) return '—'
  const minutes = Math.max(0, Math.floor((now - Date.parse(fromIso)) / 60000))
  const h = Math.floor(minutes / 60)
  const m = minutes % 60
  if (h === 0) return `${m} min`
  return `${h} h ${m} min`
}

/** En ligne : durée depuis la connexion. Hors ligne : date de dernière activité. */
export function formatLastSeen(iso: string | null, online: boolean, now: number): string {
  if (!iso) return '—'
  if (online) return formatDuration(iso, now)
  return new Date(iso).toLocaleString('fr-FR', { dateStyle: 'short', timeStyle: 'short' })
}

export function formatAgo(iso: string | null, now: number): string {
  if (!iso) return ''
  const s = Math.max(0, Math.floor((now - Date.parse(iso)) / 1000))
  if (s < 60) return `il y a ${s} s`
  if (s < 3600) return `il y a ${Math.floor(s / 60)} min`
  return `il y a ${Math.floor(s / 3600)} h`
}

export function formatClock(iso: string): string {
  return new Date(iso).toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit', second: '2-digit' })
}

/** Vidéo importée (convertie en animation à l'import). */
export function isVideo(media: Media): boolean {
  // Vidéos importées avant la lecture au fil de l'eau : stockées en GIF, reconnues au nom.
  return !!media.video || /\.(mp4|m4v|mov|webm|mkv|avi)$/i.test(media.name)
}

export function mediaSummary(media: Media): string {
  if (!media.animated) return 'Image fixe'
  const kind = isVideo(media) ? 'Vidéo' : 'GIF animé'
  return `${kind} · ${media.frame_count} images · lecture en boucle`
}

export const ACTION_LABELS: Record<RemoteAction, string> = {
  prev: 'Précédente',
  next: 'Suivante',
  brightness: 'Luminosité',
  cycle_color_mode: 'Couleur',
  toggle_flip_h: 'Miroir H',
  toggle_flip_v: 'Miroir V',
  cycle_fit_mode: 'Fit',
}

export const SOURCE_LABELS: Record<EventSource, string> = {
  remote: 'Télécommande',
  app: 'App web',
  display: 'Panneau LED',
}

export function rgbToHex({ r, g, b }: Rgb): string {
  return `#${[r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('')}`
}

export function hexToRgb(hex: string): Rgb {
  const v = Number.parseInt(hex.slice(1), 16)
  return { r: (v >> 16) & 255, g: (v >> 8) & 255, b: v & 255 }
}

// Appels de l'API REST (docs/conception.md §4.5).
import type { AuthUser, Devices, DisplayCommand, Media, RenderOptions } from '@/types'

const BASE = '/api'

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
  ) {
    super(message)
  }
}

let onUnauthorized: (() => void) | null = null

/** Appelé quand le serveur répond 401 hors des routes de connexion (session expirée). */
export function setUnauthorizedHandler(handler: () => void) {
  onUnauthorized = handler
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const headers = init.body && !(init.body instanceof FormData) ? { 'Content-Type': 'application/json' } : undefined
  const response = await fetch(`${BASE}${path}`, { ...init, headers: { ...headers, ...init.headers } })
  if (response.status === 401 && !path.startsWith('/auth/')) onUnauthorized?.()
  if (!response.ok) {
    const text = await response.text().catch(() => '')
    throw new ApiError(response.status, text || `Erreur ${response.status}`)
  }
  if (response.status === 204) return undefined as T
  const type = response.headers.get('content-type') ?? ''
  return (type.includes('application/json') ? response.json() : undefined) as Promise<T>
}

const json = (method: string, body: unknown): RequestInit => ({ method, body: JSON.stringify(body) })

interface LoginResponse {
  token: string
  user: AuthUser
}

export const api = {
  // Connexion : la session est un cookie HttpOnly posé par le serveur.
  authStatus: () => request<{ has_users: boolean }>('/auth/status'),
  me: () => request<AuthUser>('/auth/me'),
  login: (username: string, password: string) =>
    request<LoginResponse>('/auth/login', json('POST', { username, password })),
  setup: (username: string, password: string) =>
    request<LoginResponse>('/auth/setup', json('POST', { username, password })),
  logout: () => request<void>('/auth/logout', { method: 'POST' }),
  users: () => request<AuthUser[]>('/users'),
  createUser: (username: string, password: string) =>
    request<AuthUser>('/users', json('POST', { username, password })),
  deleteUser: (username: string) => request<void>(`/users/${encodeURIComponent(username)}`, { method: 'DELETE' }),

  devices: () => request<Devices>('/devices'),

  setOptions: (options: RenderOptions) => request<void>('/display/options', json('PUT', options)),
  /** value : 0..1 */
  setBrightness: (value: number) => request<void>('/display/brightness', json('PUT', { value })),
  play: (mediaId: string) => request<void>('/display/play', json('POST', { media_id: mediaId })),
  command: (action: DisplayCommand) => request<void>('/display/command', json('POST', { action })),
  /** Position dans l'animation affichée (ms depuis le début de la boucle). */
  seek: (positionMs: number) => request<void>('/display/seek', json('POST', { position_ms: Math.round(positionMs) })),

  media: () => request<Media[]>('/media'),
  /**
   * Import (jusqu'à 400 Mo par fichier). XMLHttpRequest plutôt que fetch pour
   * suivre la progression de l'envoi : `onProgress` reçoit 0..1.
   */
  upload: (files: File[], onProgress?: (ratio: number) => void) =>
    new Promise<Media[]>((resolve, reject) => {
      const data = new FormData()
      for (const file of files) data.append('image', file, file.name)
      const xhr = new XMLHttpRequest()
      xhr.open('POST', `${BASE}/media`)
      xhr.upload.onprogress = (e) => {
        if (e.lengthComputable) onProgress?.(e.loaded / e.total)
      }
      xhr.onload = () => {
        if (xhr.status === 401) onUnauthorized?.()
        if (xhr.status >= 200 && xhr.status < 300) resolve(JSON.parse(xhr.responseText) as Media[])
        else reject(new ApiError(xhr.status, xhr.responseText || `Erreur ${xhr.status}`))
      }
      xhr.onerror = () => reject(new ApiError(0, 'Envoi interrompu : serveur injoignable.'))
      xhr.send(data)
    }),
  deleteMedia: (id: string) => request<void>(`/media/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  thumbnailUrl: (id: string) => `${BASE}/media/${encodeURIComponent(id)}/thumbnail`,
  /** Bande son d'une vidéo (AAC), lue en phase avec le panneau. */
  audioUrl: (id: string) => `${BASE}/media/${encodeURIComponent(id)}/audio`,
  /**
   * Bande son dégradée (WAV) : `bits` 2..16 et `downsample` 1..32. Le serveur
   * décode le m4a, applique le bitcrush et garde la durée de la piste.
   */
  bitcrushAudioUrl: (id: string, bits: number, downsample: number) =>
    `${BASE}/media/${encodeURIComponent(id)}/bitcrush_audio?bits=${bits}&downsample=${downsample}`,
  /** Rendu converti pour le panneau : PNG (image fixe) ou GIF animé. */
  previewUrl: (id: string, version: string) =>
    `${BASE}/media/${encodeURIComponent(id)}/preview?v=${encodeURIComponent(version)}`,
}

export function appSocketUrl(): string {
  const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:'
  return `${protocol}//${location.host}/ws/app`
}

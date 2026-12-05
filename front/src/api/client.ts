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

  media: () => request<Media[]>('/media'),
  upload: (files: File[]) => {
    const data = new FormData()
    for (const file of files) data.append('image', file, file.name)
    return request<Media[]>('/media', { method: 'POST', body: data })
  },
  deleteMedia: (id: string) => request<void>(`/media/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  thumbnailUrl: (id: string) => `${BASE}/media/${encodeURIComponent(id)}/thumbnail`,
  /** Rendu converti pour le panneau : PNG (image fixe) ou GIF animé. */
  previewUrl: (id: string, version: string) =>
    `${BASE}/media/${encodeURIComponent(id)}/preview?v=${encodeURIComponent(version)}`,
}

export function appSocketUrl(): string {
  const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:'
  return `${protocol}//${location.host}/ws/app`
}

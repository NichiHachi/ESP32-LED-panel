import type { Devices, DisplayCommand, JournalEntry, Media, Preview, RenderOptions } from '@/types'

const BASE = '/api'

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
  ) {
    super(message)
  }
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const headers = init.body && !(init.body instanceof FormData) ? { 'Content-Type': 'application/json' } : undefined
  const response = await fetch(`${BASE}${path}`, { ...init, headers: { ...headers, ...init.headers } })
  if (!response.ok) {
    const text = await response.text().catch(() => '')
    throw new ApiError(response.status, text || `Erreur ${response.status}`)
  }
  if (response.status === 204) return undefined as T
  const type = response.headers.get('content-type') ?? ''
  return (type.includes('application/json') ? response.json() : undefined) as Promise<T>
}

const json = (method: string, body: unknown): RequestInit => ({ method, body: JSON.stringify(body) })

export const api = {
  devices: () => request<Devices>('/devices'),
  renameDevice: (id: string, name: string) => request<void>(`/devices/${encodeURIComponent(id)}`, json('PATCH', { name })),

  setOptions: (options: RenderOptions) => request<void>('/display/options', json('PUT', options)),
  setBrightness: (value: number) => request<void>('/display/brightness', json('PUT', { value })),
  play: (mediaId: string) => request<void>('/display/play', json('POST', { media_id: mediaId })),
  command: (action: DisplayCommand) => request<void>('/display/command', json('POST', { action })),
  identify: () => request<void>('/display/identify', { method: 'POST' }),
  restart: () => request<void>('/display/restart', { method: 'POST' }),

  setRemoteTestMode: (enabled: boolean) => request<void>('/remote/test-mode', json('PUT', { enabled })),

  media: () => request<Media[]>('/media'),
  upload: (files: File[]) => {
    const data = new FormData()
    for (const file of files) data.append('image', file, file.name)
    return request<Media[]>('/media', { method: 'POST', body: data })
  },
  deleteMedia: (id: string) => request<void>(`/media/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  renameMedia: (id: string, name: string) => request<void>(`/media/${encodeURIComponent(id)}`, json('PATCH', { name })),
  thumbnailUrl: (id: string) => `${BASE}/media/${encodeURIComponent(id)}/thumbnail`,
  preview: (id: string) => request<Preview>(`/media/${encodeURIComponent(id)}/preview`),

  journal: () => request<JournalEntry[]>('/journal'),
}

export function appSocketUrl(): string {
  const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:'
  return `${protocol}//${location.host}/ws/app`
}

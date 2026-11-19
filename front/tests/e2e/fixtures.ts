import { test as base, expect, type Page, type WebSocketRoute } from '@playwright/test'
import type { AppEvent, Devices, JournalEntry, Media, Preview } from '../../src/types'
import { scenePng, thumbnailPng } from './png'

/** Instant figé de tous les tests (heure de Paris de la maquette). */
export const NOW = new Date('2026-11-19T14:32:20+01:00')
const ago = (seconds: number) => new Date(NOW.getTime() - seconds * 1000).toISOString()

const MEDIA_SPECS: [string, boolean, [number, number, number]][] = [
  ['chat.gif', true, [240, 200, 60]],
  ['logo.png', false, [90, 160, 255]],
  ['halteroman.gif', true, [255, 120, 80]],
  ['mario.png', false, [230, 70, 70]],
  ['nuit.jpg', false, [60, 60, 150]],
  ['texte.png', false, [120, 220, 160]],
  ['feu.gif', true, [255, 140, 40]],
  ['coeur.png', false, [240, 90, 140]],
  ['pluie.gif', true, [80, 140, 220]],
  ['etoile.png', false, [250, 220, 90]],
  ['robot.png', false, [140, 150, 170]],
  ['vague.gif', true, [60, 180, 200]],
]

export function makeMedia(): Media[] {
  return MEDIA_SPECS.map(([name, animated], i) => ({
    id: `m${i + 1}`,
    name,
    animated,
    frame_count: animated ? (name === 'halteroman.gif' ? 24 : 12) : 1,
    created_at: ago(86400 * (12 - i)),
  }))
}

export function makeDevices(): Devices {
  return {
    display: {
      id: 'panel-A1B2C3',
      name: 'Panneau LED',
      online: true,
      firmware: '1.2.0',
      profile: 'sum2030-2x32x32',
      ip: '192.168.1.42',
      rssi: -58,
      connected_since: ago(2 * 3600 + 14 * 60 + 5),
      caps: { width: 64, height: 32, chain_length: 2, driver: 'SUM2030', max_fps: 290 },
      options: {
        fit_mode: 'LETTERBOX',
        color_mode: 'RGB888',
        background_color: { r: 0, g: 0, b: 0 },
        contrast: 1,
        gamma: 1,
        rotation_deg: 0,
        flip_horizontal: false,
        flip_vertical: true,
      },
      brightness: 0.62,
      current_media: 'm3',
      gallery_index: 2,
      paused: false,
    },
    remote: {
      id: 'remote-7F3A21',
      name: 'Télécommande',
      online: true,
      firmware: '1.0.0',
      ip: '192.168.1.57',
      button_count: 6,
      has_potentiometer: true,
      last_action: 'next',
      last_action_at: ago(12),
      test_mode: false,
    },
  }
}

export function makeJournal(): JournalEntry[] {
  const at = (hms: string) => new Date(`2026-11-19T${hms}+01:00`).toISOString()
  return [
    { at: at('14:32:08'), source: 'remote', kind: 'action', message: 'Suivante → halteroman.gif (3/12)' },
    { at: at('14:31:40'), source: 'remote', kind: 'action', message: 'Luminosité 75 % → 62 %' },
    { at: at('14:30:02'), source: 'app', kind: 'action', message: 'Miroir vertical activé' },
    { at: at('14:28:51'), source: 'app', kind: 'action', message: 'Import de halteroman.gif (24 images)' },
    { at: at('12:18:30'), source: 'display', kind: 'connection', message: 'Connecté (192.168.1.42)' },
    { at: at('12:18:27'), source: 'remote', kind: 'connection', message: 'Connectée (192.168.1.57)' },
  ]
}

export interface RecordedRequest {
  method: string
  path: string
  body: unknown
}

export interface MockOptions {
  devices?: Devices
  media?: Media[]
  journal?: JournalEntry[]
  /** Serveur injoignable : toutes les requêtes échouent. */
  offline?: boolean
}

export interface Backend {
  requests: RecordedRequest[]
  devices: Devices
  media: Media[]
  push(event: AppEvent): void
  waitForRequest(method: string, path: string): Promise<RecordedRequest>
}

const SCENE = scenePng().toString('base64')

export async function mockBackend(page: Page, options: MockOptions = {}): Promise<Backend> {
  const devices = options.devices ?? makeDevices()
  const media = options.media ?? makeMedia()
  const journal = options.journal ?? makeJournal()
  const requests: RecordedRequest[] = []
  const waiters: { method: string; path: string; resolve: (r: RecordedRequest) => void }[] = []
  let socket: WebSocketRoute | undefined

  const record = (req: RecordedRequest) => {
    requests.push(req)
    for (const w of [...waiters]) {
      if (w.method === req.method && w.path === req.path) {
        waiters.splice(waiters.indexOf(w), 1)
        w.resolve(req)
      }
    }
  }

  // Prédicat sur le chemin : un glob « **/api/** » attraperait aussi le module Vite /src/api/client.ts.
  await page.route((url) => url.pathname.startsWith('/api/'), async (route) => {
    if (options.offline) return route.abort('connectionrefused')
    const request = route.request()
    const method = request.method()
    const path = new URL(request.url()).pathname.replace(/^\/api/, '')
    const json = (body: unknown) => route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(body) })

    if (method === 'GET') {
      if (path === '/devices') return json(devices)
      if (path === '/media') return json(media)
      if (path === '/journal') return json(journal)
      const thumb = path.match(/^\/media\/(m\d+)\/thumbnail$/)
      if (thumb) {
        const index = Math.max(0, media.findIndex((m) => m.id === thumb[1]))
        const color = MEDIA_SPECS[index % MEDIA_SPECS.length][2]
        return route.fulfill({ status: 200, contentType: 'image/png', body: thumbnailPng(color, index) })
      }
      if (/^\/media\/[^/]+\/preview$/.test(path)) {
        const preview: Preview = { width: 64, height: 32, frames: [{ png_base64: SCENE, delay_ms: 100 }] }
        return json(preview)
      }
      return route.fulfill({ status: 404, body: 'introuvable' })
    }

    let body: unknown = null
    const type = request.headers()['content-type'] ?? ''
    if (type.includes('application/json')) body = request.postDataJSON()
    else if (type.includes('multipart/form-data')) body = { multipart: true, size: request.postDataBuffer()?.length ?? 0 }
    record({ method, path, body })

    if (method === 'POST' && path === '/media') {
      const added: Media = {
        id: `m${media.length + 1}`,
        name: 'nouveau.png',
        animated: false,
        frame_count: 1,
        created_at: NOW.toISOString(),
      }
      media.push(added)
      return json([added])
    }
    return route.fulfill({ status: 204 })
  })

  await page.routeWebSocket('**/ws/app', (ws) => {
    if (options.offline) {
      ws.close()
      return
    }
    socket = ws
  })

  return {
    requests,
    devices,
    media,
    push(event) {
      if (!socket) throw new Error('/ws/app non connecté')
      socket.send(JSON.stringify(event))
    },
    waitForRequest(method, path) {
      const found = requests.find((r) => r.method === method && r.path === path)
      if (found) return Promise.resolve(found)
      return new Promise((resolve) => waiters.push({ method, path, resolve }))
    },
  }
}

/** Fixture commune : horloge figée + échec du test sur toute erreur console. */
export const test = base.extend<{ consoleErrors: string[] }>({
  consoleErrors: [
    async ({ page }, use) => {
      const errors: string[] = []
      page.on('pageerror', (e) => errors.push(e.message))
      page.on('console', (msg) => {
        if (msg.type() === 'error' && !/Failed to load resource|ERR_CONNECTION_REFUSED|WebSocket/.test(msg.text()))
          errors.push(msg.text())
      })
      await page.clock.setFixedTime(NOW)
      await use(errors)
      expect(errors, 'erreurs dans la console').toEqual([])
    },
    { auto: true },
  ],
})

export { expect }

/** Attend que l'aperçu de la matrice soit dessiné. */
export async function waitForMatrix(page: Page) {
  await expect(page.getByTestId('led-canvas')).toBeVisible()
  await page.waitForFunction(() => {
    const canvas = document.querySelector<HTMLCanvasElement>('[data-testid="led-canvas"]')
    if (!canvas || canvas.width === 0) return false
    const ctx = canvas.getContext('2d')!
    // Centre de la LED (46, 10) de la matrice 64×32, au milieu du soleil :
    // elle doit être jaune une fois l'aperçu décodé.
    const x = Math.floor(((46 + 0.5) / 64) * canvas.width)
    const y = Math.floor(((10 + 0.5) / 32) * canvas.height)
    const [r, g] = ctx.getImageData(x, y, 1, 1).data
    return r > 120 && g > 80
  })
}

/** Attend le chargement de toutes les vignettes visibles. */
export async function waitForImages(page: Page) {
  await page.waitForFunction(() => Array.from(document.images).every((img) => img.complete && img.naturalWidth > 0))
}

import { test as base, expect, type Page, type WebSocketRoute } from '@playwright/test'
import type { AppEvent, AuthUser, Devices, JournalEntry, Media } from '../../src/types'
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
    file: `m${i + 1}.${name.split('.').pop()}`,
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
      firmware: '2.0.0',
      last_seen: ago(2 * 3600 + 14 * 60 + 5),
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
      hw_brightness: 39,
      current_media: 'm3',
      gallery_index: 2,
      paused: false,
      playback: null,
      server_time: NOW.toISOString(),
    },
    remote: {
      id: 'remote-7F3A21',
      name: 'Télécommande',
      online: true,
      firmware: '1.0.0',
      last_seen: ago(3 * 3600),
      button_count: 6,
      has_potentiometer: true,
      last_action: 'next',
    },
  }
}

export function makeJournal(): JournalEntry[] {
  const at = (hms: string) => new Date(`2026-11-19T${hms}+01:00`).toISOString()
  return [
    { at: at('14:32:08'), source: 'remote', kind: 'action', message: 'Suivante → halteroman.gif (3/12)', action: 'next' },
    { at: at('14:31:40'), source: 'remote', kind: 'action', message: 'Luminosité 75 % → 62 %', action: 'brightness' },
    { at: at('14:30:02'), source: 'app', kind: 'action', message: 'Miroir vertical activé' },
    { at: at('14:28:51'), source: 'app', kind: 'action', message: 'Import de halteroman.gif (24 images)' },
    { at: at('12:18:30'), source: 'display', kind: 'connection', message: 'Connecté' },
    { at: at('12:18:27'), source: 'remote', kind: 'connection', message: 'Connectée' },
  ]
}

export interface RecordedRequest {
  method: string
  path: string
  body: unknown
  /** Ordre d'arrivée (toutes requêtes confondues, aperçus compris). */
  seq: number
}

export interface MockOptions {
  devices?: Devices
  media?: Media[]
  journal?: JournalEntry[]
  /** Serveur injoignable : toutes les requêtes échouent. */
  offline?: boolean
  /** Aperçu servi à la place de la scène PNG (ex. GIF de test). */
  preview?: { body: Buffer; contentType: string }
  /** Bande son servie par `/media/{id}/audio` (vidéo avec son). */
  audio?: Buffer
  /** Session ouverte au chargement (défaut : connecté en tant que « alex »). */
  loggedIn?: boolean
  /** Faux : aucun compte n'existe encore (écran de création du premier compte). */
  hasUsers?: boolean
}

/** Compte de test : alex / secret123. */
export const TEST_USER = { username: 'alex', password: 'secret123' }

export interface Backend {
  requests: RecordedRequest[]
  devices: Devices
  media: Media[]
  users: AuthUser[]
  /** Simule l'expiration de la session côté serveur. */
  expireSession(): void
  push(event: AppEvent): void
  waitForRequest(method: string, path: string): Promise<RecordedRequest>
}

const SCENE = scenePng()

export async function mockBackend(page: Page, options: MockOptions = {}): Promise<Backend> {
  const devices = options.devices ?? makeDevices()
  const media = options.media ?? makeMedia()
  const journal = options.journal ?? makeJournal()
  const requests: RecordedRequest[] = []
  const waiters: { method: string; path: string; resolve: (r: RecordedRequest) => void }[] = []
  let socket: WebSocketRoute | undefined
  let seq = 0
  /** Comme le vrai serveur : chaque changement est confirmé par display_state. */
  const confirm = () => socket?.send(JSON.stringify({ type: 'display_state', display: devices.display }))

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
  const users: AuthUser[] =
    options.hasUsers === false ? [] : [{ username: TEST_USER.username, created_at: ago(86400 * 30) }]
  let session: string | null = options.loggedIn === false || options.hasUsers === false ? null : TEST_USER.username

  await page.route((url) => url.pathname.startsWith('/api/'), async (route) => {
    if (options.offline) return route.abort('connectionrefused')
    const request = route.request()
    const method = request.method()
    const path = new URL(request.url()).pathname.replace(/^\/api/, '')
    const json = (body: unknown, status = 200) =>
      route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
    const text = (status: number, body: string) => route.fulfill({ status, contentType: 'text/plain', body })
    const payload = () => (request.postData() ? request.postDataJSON() : null)

    // --- Authentification (comme back/src/auth.rs) ---------------------------
    if (path === '/auth/status') return json({ has_users: users.length > 0 })
    if (path === '/auth/login' && method === 'POST') {
      const { username, password } = payload()
      record({ method, path, body: { username }, seq: ++seq })
      const user = users.find((u) => u.username.toLowerCase() === String(username).toLowerCase())
      if (!user || password !== TEST_USER.password) return text(401, 'Identifiant ou mot de passe incorrect.')
      session = user.username
      return json({ token: 'jeton', user })
    }
    if (path === '/auth/setup' && method === 'POST') {
      const { username } = payload()
      record({ method, path, body: { username }, seq: ++seq })
      if (users.length > 0) return text(403, 'Un compte existe déjà : connectez-vous.')
      const user = { username, created_at: NOW.toISOString() }
      users.push(user)
      session = username
      return json({ token: 'jeton', user }, 201)
    }
    if (path === '/auth/logout' && method === 'POST') {
      record({ method, path, body: null, seq: ++seq })
      session = null
      return route.fulfill({ status: 204 })
    }
    if (!session) return text(401, 'Connexion requise.')
    if (path === '/auth/me') return json(users.find((u) => u.username === session))
    if (path === '/users' && method === 'GET') return json(users)
    if (path === '/users' && method === 'POST') {
      const { username, password } = payload()
      record({ method, path, body: { username }, seq: ++seq })
      if (String(password).length < 6) return text(400, 'Mot de passe : 6 caractères minimum.')
      if (users.some((u) => u.username.toLowerCase() === String(username).toLowerCase()))
        return text(409, `L'utilisateur « ${username} » existe déjà.`)
      const user = { username, created_at: NOW.toISOString() }
      users.push(user)
      return json(user, 201)
    }
    const userPath = path.match(/^\/users\/(.+)$/)
    if (userPath && method === 'DELETE') {
      record({ method, path, body: null, seq: ++seq })
      const name = decodeURIComponent(userPath[1])
      users.splice(users.findIndex((u) => u.username === name), 1)
      return route.fulfill({ status: 204 })
    }

    if (method === 'GET') {
      if (path === '/devices') return json(devices)
      if (path === '/media') return json(media)
      const thumb = path.match(/^\/media\/(m\d+)\/thumbnail$/)
      if (thumb) {
        const index = Math.max(0, media.findIndex((m) => m.id === thumb[1]))
        const color = MEDIA_SPECS[index % MEDIA_SPECS.length][2]
        return route.fulfill({ status: 200, contentType: 'image/png', body: thumbnailPng(color, index) })
      }
      if (/^\/media\/[^/]+\/(audio|bitcrush_audio)$/.test(path)) {
        record({ method, path, body: null, seq: ++seq })
        if (!options.audio) return route.fulfill({ status: 404, body: 'pas de son' })
        // Comme le vrai serveur : lectures partielles (Range), indispensables au saut.
        // Le bitcrush renvoie un WAV ; le contenu importe peu ici, seul le calage compte.
        const audio = options.audio
        const crunchy = path.endsWith('/bitcrush_audio')
        const range = request.headers()['range']?.match(/bytes=(\d+)-(\d*)/)
        const headers = { 'Accept-Ranges': 'bytes', 'Content-Type': crunchy ? 'audio/wav' : 'audio/mp4' }
        if (!range) return route.fulfill({ status: 200, headers, body: audio })
        const start = Number(range[1])
        const end = range[2] ? Math.min(Number(range[2]), audio.length - 1) : audio.length - 1
        return route.fulfill({
          status: 206,
          headers: { ...headers, 'Content-Range': `bytes ${start}-${end}/${audio.length}` },
          body: audio.subarray(start, end + 1),
        })
      }
      if (/^\/media\/[^/]+\/preview$/.test(path)) {
        record({ method, path, body: new URL(request.url()).searchParams.get('v'), seq: ++seq })
        const preview = options.preview ?? { body: SCENE, contentType: 'image/png' }
        return route.fulfill({ status: 200, contentType: preview.contentType, body: preview.body })
      }
      return route.fulfill({ status: 404, body: 'introuvable' })
    }

    let body: unknown = null
    const type = request.headers()['content-type'] ?? ''
    if (type.includes('application/json')) body = request.postDataJSON()
    else if (type.includes('multipart/form-data')) body = { multipart: true, size: request.postDataBuffer()?.length ?? 0 }
    record({ method, path, body, seq: ++seq })

    if (devices.display && method === 'PUT' && path === '/display/options') {
      devices.display.options = body as typeof devices.display.options
      confirm()
    }
    if (devices.display && method === 'POST' && path === '/display/play') {
      devices.display.current_media = (body as { media_id: string }).media_id
      confirm()
    }

    if (method === 'POST' && path === '/media') {
      const added: Media = {
        id: `m${media.length + 1}`,
        name: 'nouveau.png',
        file: `m${media.length + 1}.png`,
        animated: false,
        frame_count: 1,
        created_at: NOW.toISOString(),
      }
      media.push(added)
      return route.fulfill({ status: 201, contentType: 'application/json', body: JSON.stringify([added]) })
    }
    return route.fulfill({ status: 204 })
  })

  await page.routeWebSocket('**/ws/app', (ws) => {
    if (options.offline || !session) {
      ws.close()
      return
    }
    socket = ws
    // Comme le serveur : le journal est rejoué à la connexion, du plus ancien au plus récent.
    for (const entry of [...journal].reverse()) ws.send(JSON.stringify({ type: 'journal', entry }))
  })

  return {
    requests,
    devices,
    media,
    users,
    expireSession() {
      session = null
    },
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

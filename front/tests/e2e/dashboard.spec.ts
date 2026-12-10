import { readFileSync } from 'node:fs'
import { truncate, writeFile } from 'node:fs/promises'
import type { Page } from '@playwright/test'
import { test, expect, mockBackend, makeDevices, NOW, waitForMatrix } from './fixtures'
import { layoutProblems } from './layout'

test.describe('Tableau de bord', () => {
  test('affiche l’état du panneau comme la maquette', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/')

    await expect(page.getByTestId('pill-display')).toContainText('Panneau')
    await expect(page.getByTestId('pill-remote')).toContainText('Télécommande')
    await expect(page.getByRole('heading', { name: 'Panneau LED' })).toBeVisible()
    await expect(page.getByTestId('panel-card')).toContainText('64 × 32 · SUM2030 · 290 Hz')
    await expect(page.getByTestId('current-media')).toHaveText('halteroman.gif')
    await expect(page.getByTestId('panel-card')).toContainText('GIF animé · 24 images · lecture en boucle')
    await expect(page.getByTestId('gallery-position')).toHaveText('3 / 12')
    await waitForMatrix(page)

    await expect(page.getByTestId('brightness-value')).toHaveText('62 %')
    await expect(page.getByRole('radio', { name: 'RGB888' })).toHaveAttribute('aria-checked', 'true')
    await expect(page.getByRole('radio', { name: 'Letterbox' })).toHaveAttribute('aria-checked', 'true')
    await expect(page.getByRole('switch', { name: 'Miroir horizontal' })).toHaveAttribute('aria-checked', 'false')
    await expect(page.getByRole('switch', { name: 'Miroir vertical' })).toHaveAttribute('aria-checked', 'true')

    await expect(page.getByTestId('gallery-strip')).toContainText('12 médias stockés sur le serveur')
    await expect(page.getByTestId('media-tile')).toHaveCount(12)
    await expect(page.locator('[data-testid="media-tile"][data-active="true"]')).toContainText('halteroman.gif')
  })

  test('précédente / suivante / pause envoient les commandes', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/')
    await page.getByTestId('btn-next').click()
    expect((await backend.waitForRequest('POST', '/display/command')).body).toEqual({ action: 'next' })
    await page.getByTestId('btn-prev').click()
    await expect.poll(() => backend.requests.map((r) => r.body)).toContainEqual({ action: 'prev' })
    await page.getByTestId('btn-pause').click()
    await expect.poll(() => backend.requests.map((r) => r.body)).toContainEqual({ action: 'pause' })
  })

  test('les réglages envoient les options du panneau', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/')

    await page.getByRole('radio', { name: 'Niveaux de gris' }).click()
    await page.getByRole('radio', { name: 'Crop' }).click()
    await page.getByRole('switch', { name: 'Miroir horizontal' }).click()

    await expect
      .poll(() => backend.requests.filter((r) => r.path === '/display/options').at(-1)?.body)
      .toMatchObject({ color_mode: 'GRAYSCALE', fit_mode: 'CROP', flip_horizontal: true, flip_vertical: true })
    await expect(page.getByRole('radio', { name: 'Niveaux de gris' })).toHaveAttribute('aria-checked', 'true')
  })

  test('le curseur de luminosité envoie une valeur 0..1', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/')
    await page.getByTestId('brightness-slider').fill('30')
    await expect(page.getByTestId('brightness-value')).toHaveText('30 %')
    expect((await backend.waitForRequest('PUT', '/display/brightness')).body).toEqual({ value: 0.3 })
  })

  test('réinitialiser remet les options par défaut', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/')
    await page.getByTestId('btn-reset').click()
    expect((await backend.waitForRequest('PUT', '/display/options')).body).toMatchObject({
      color_mode: 'RGB888',
      fit_mode: 'LETTERBOX',
      flip_vertical: false,
    })
    await expect(page.getByRole('switch', { name: 'Miroir vertical' })).toHaveAttribute('aria-checked', 'false')
  })

  test('cliquer sur une vignette l’affiche sur le panneau', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/')
    await page.getByRole('button', { name: 'Afficher mario.png sur le panneau' }).click()
    expect((await backend.waitForRequest('POST', '/display/play')).body).toEqual({ media_id: 'm4' })
    await expect(page.getByTestId('current-media')).toHaveText('mario.png')
    await expect(page.getByTestId('gallery-position')).toHaveText('4 / 12')
  })

  test('import d’une image', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/')
    await page.getByTestId('upload-input').setInputFiles({
      name: 'nouveau.png',
      mimeType: 'image/png',
      buffer: Buffer.from([0x89, 0x50, 0x4e, 0x47]),
    })
    expect((await backend.waitForRequest('POST', '/media')).body).toMatchObject({ multipart: true })
    await expect(page.getByTestId('media-tile')).toHaveCount(13)
  })

  test('display_state sur /ws/app met l’écran à jour (télécommande)', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/')
    await expect(page.getByTestId('current-media')).toHaveText('halteroman.gif')

    const devices = makeDevices()
    devices.display!.current_media = 'm4'
    devices.display!.hw_brightness = 19
    devices.display!.options.color_mode = 'GRAYSCALE'
    backend.push({ type: 'display_state', display: devices.display })

    await expect(page.getByTestId('current-media')).toHaveText('mario.png')
    await expect(page.getByTestId('brightness-value')).toHaveText('30 %')
    await expect(page.getByRole('radio', { name: 'Niveaux de gris' })).toHaveAttribute('aria-checked', 'true')
  })

  test('panneau hors ligne : contrôles désactivés', async ({ page }) => {
    const devices = makeDevices()
    devices.display!.online = false
    await mockBackend(page, { devices })
    await page.goto('/')
    await expect(page.getByTestId('pill-display')).toHaveAttribute('data-online', 'false')
    await expect(page.getByTestId('panel-card')).toContainText('Panneau hors ligne')
    await expect(page.getByTestId('btn-next')).toBeDisabled()
    await expect(page.getByTestId('btn-pause')).toBeDisabled()
    await expect(page.getByTestId('brightness-slider')).toBeDisabled()
    await expect(page.getByRole('radio', { name: 'RGB565' })).toBeDisabled()
  })
})

test.describe('Aperçu de la matrice', () => {
  test('l’aperçu est rechargé après la confirmation du serveur, pas avant', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/')
    await waitForMatrix(page)
    const previews = () => backend.requests.filter((r) => r.path.endsWith('/preview'))
    expect(previews()).toHaveLength(1)

    await page.getByRole('radio', { name: 'Niveaux de gris' }).click()
    const put = await backend.waitForRequest('PUT', '/display/options')
    await expect.poll(() => previews().length).toBe(2)
    const reload = previews()[1]
    expect(reload.seq, 'aperçu demandé après l’envoi des réglages').toBeGreaterThan(put.seq)
    expect(String(reload.body)).toContain('GRAYSCALE')

    // Changement de média : même règle.
    await page.getByRole('button', { name: 'Afficher mario.png sur le panneau' }).click()
    const play = await backend.waitForRequest('POST', '/display/play')
    await expect.poll(() => previews().length).toBe(3)
    expect(previews()[2].seq).toBeGreaterThan(play.seq)
    expect(previews()[2].path).toContain('/media/m4/')
  })

  test('un fichier de plus de 400 Mo est refusé sans être envoyé', async ({ page }, info) => {
    const backend = await mockBackend(page)
    await page.goto('/')
    // Fichier « creux » de 400 Mo + 1 octet : créé instantanément, sans rien écrire.
    const file = info.outputPath('enorme.mp4')
    await writeFile(file, '')
    await truncate(file, 400 * 1024 * 1024 + 1)
    await page.getByTestId('upload-input').setInputFiles(file)
    await expect(page.getByTestId('error-banner')).toContainText('enorme.mp4')
    await expect(page.getByTestId('error-banner')).toContainText('400 Mo')
    expect(backend.requests.filter((r) => r.path === '/media')).toHaveLength(0)
  })
})

test.describe('Synchronisation aperçu / panneau', () => {
  const SYNC_GIF = { body: readFileSync(new URL('./assets/sync.gif', import.meta.url)), contentType: 'image/gif' }

  /** Couleur dominante de la LED centrale de l'aperçu (frames : rouge, vert, bleu, jaune). */
  const centerColor = (page: Page) =>
    page.evaluate(() => {
      const canvas = document.querySelector<HTMLCanvasElement>('[data-testid="led-canvas"]')
      if (!canvas || canvas.width === 0) return 'absent' // pas encore rendu : expect.poll réessaie
      const [r, g, b] = canvas
        .getContext('2d')!
        .getImageData(Math.floor(canvas.width * (32.5 / 64)), Math.floor(canvas.height * (16.5 / 32)), 1, 1).data
      if (r > 100 && g > 100) return 'jaune'
      if (r > 100) return 'rouge'
      if (g > 100) return 'vert'
      if (b > 100) return 'bleu'
      return 'éteint'
    })

  test('l’aperçu animé affiche la frame de l’horloge du panneau', async ({ page }) => {
    const devices = makeDevices()
    // 450 ms après le début : frame 3 (200 ms par frame) → bleu.
    devices.display!.playback = { started_at: new Date(NOW.getTime() - 450).toISOString(), paused_at_ms: null, duration_ms: 800 }
    const backend = await mockBackend(page, { devices, preview: SYNC_GIF })
    await page.goto('/')
    await expect.poll(() => centerColor(page)).toBe('bleu')

    // Pause publiée par le panneau à 650 ms : frame 4 (jaune), figée.
    devices.display!.playback = { started_at: devices.display!.playback.started_at, paused_at_ms: 650, duration_ms: 800 }
    devices.display!.paused = true
    backend.push({ type: 'display_state', display: devices.display })
    await expect.poll(() => centerColor(page)).toBe('jaune')

    // Nouveau départ de l'animation sur le panneau : retour à la frame 1.
    devices.display!.playback = { started_at: NOW.toISOString(), paused_at_ms: null, duration_ms: 800 }
    devices.display!.paused = false
    backend.push({ type: 'display_state', display: devices.display })
    await expect.poll(() => centerColor(page)).toBe('rouge')
  })

  test('l’écart d’horloge entre serveur et navigateur est corrigé', async ({ page }) => {
    const devices = makeDevices()
    // Serveur en avance de 10 s sur le navigateur : son « maintenant » est NOW + 10 s.
    const serverNow = NOW.getTime() + 10_000
    devices.display!.server_time = new Date(serverNow).toISOString()
    devices.display!.playback = { started_at: new Date(serverNow - 250).toISOString(), paused_at_ms: null, duration_ms: 800 }
    await mockBackend(page, { devices, preview: SYNC_GIF })
    await page.goto('/')
    // 250 ms écoulées côté serveur → frame 2 (vert), malgré l'écart de 10 s.
    await expect.poll(() => centerColor(page)).toBe('vert')
  })
})

test.describe('Vidéos', () => {
  test('le sélecteur accepte les MP4 et la limite affichée est 400 Mo', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/galerie')
    await expect(page.getByTestId('upload-input')).toHaveAttribute('accept', /video\/mp4/)
    await expect(page.getByTestId('upload-tile')).toContainText('MP4 — 400 Mo max')
  })

  test('une vidéo importée porte le badge MP4', async ({ page }) => {
    const { makeMedia } = await import('./fixtures')
    const media = makeMedia()
    media[0] = { ...media[0], name: 'clip.mp4', file: 'm1.gif', animated: true, frame_count: 250 }
    await mockBackend(page, { media })
    await page.goto('/galerie')
    const tile = page.getByTestId('media-tile').first()
    await expect(tile).toContainText('clip.mp4')
    await expect(tile.locator('.badge-gif')).toHaveText('MP4')
  })
})

test.describe('Barre de progression', () => {
  const SYNC_GIF = { body: readFileSync(new URL('./assets/sync.gif', import.meta.url)), contentType: 'image/gif' }

  test('masquée pour une image fixe ou sans horloge du panneau', async ({ page }) => {
    const devices = makeDevices()
    devices.display!.current_media = 'm2' // logo.png, image fixe
    devices.display!.playback = { started_at: NOW.toISOString(), paused_at_ms: null, duration_ms: 800 }
    await mockBackend(page, { devices })
    await page.goto('/')
    await expect(page.getByTestId('current-media')).toHaveText('logo.png')
    await expect(page.getByTestId('seek-bar')).toHaveCount(0)
  })

  test('affiche la position et déplace la lecture', async ({ page }) => {
    const devices = makeDevices()
    // 4 frames de 200 ms ; 450 ms écoulées (horloge figée) → frame 3.
    devices.display!.playback = { started_at: new Date(NOW.getTime() - 450).toISOString(), paused_at_ms: null, duration_ms: 800 }
    const backend = await mockBackend(page, { devices, preview: SYNC_GIF })
    await page.goto('/')
    await expect(page.getByTestId('seek-duration')).toHaveText('0:00,8')
    await expect(page.getByTestId('seek-position')).toHaveText('0:00,4')

    // Glisser à 650 ms : position envoyée au serveur, aperçu sur la frame 4 (jaune).
    await page.getByTestId('seek-slider').fill('650')
    await expect(page.getByTestId('seek-position')).toHaveText('0:00,6')
    await expect
      .poll(() => backend.requests.filter((r) => r.path === '/display/seek').at(-1)?.body)
      .toEqual({ position_ms: 650 })
    await expect
      .poll(() =>
        page.evaluate(() => {
          const canvas = document.querySelector<HTMLCanvasElement>('[data-testid="led-canvas"]')
          if (!canvas || canvas.width === 0) return null
          // Centre de la LED (32, 16) : le centre exact du canvas tombe entre deux LED.
          const x = Math.floor(canvas.width * (32.5 / 64))
          const y = Math.floor(canvas.height * (16.5 / 32))
          const [r, g] = canvas.getContext('2d')!.getImageData(x, y, 1, 1).data
          return r > 100 && g > 100 ? 'jaune' : 'autre'
        }),
      )
      .toBe('jaune')
  })

  test('mise en page avec la barre', async ({ page }) => {
    const devices = makeDevices()
    devices.display!.playback = { started_at: NOW.toISOString(), paused_at_ms: null, duration_ms: 800 }
    await mockBackend(page, { devices, preview: SYNC_GIF })
    await page.goto('/')
    await expect(page.getByTestId('seek-bar')).toBeVisible()
    expect(await layoutProblems(page)).toEqual([])
  })
})

test.describe('Aperçu vidéo (MP4)', () => {
  const SYNC_MP4 = { body: readFileSync(new URL('./assets/sync.mp4', import.meta.url)), contentType: 'video/mp4' }

  /** Couleur de la LED (32, 16) : 4 segments de 200 ms rouge, vert, bleu, jaune. */
  const ledColor = (page: Page) =>
    page.evaluate(() => {
      const canvas = document.querySelector<HTMLCanvasElement>('[data-testid="led-canvas"]')
      if (!canvas || canvas.width === 0) return 'absent'
      const x = Math.floor(canvas.width * (32.5 / 64))
      const y = Math.floor(canvas.height * (16.5 / 32))
      const [r, g, b] = canvas.getContext('2d')!.getImageData(x, y, 1, 1).data
      if (r > 100 && g > 100) return 'jaune'
      if (r > 100) return 'rouge'
      if (g > 100) return 'vert'
      if (b > 100) return 'bleu'
      return 'éteint'
    })

  test('la vidéo de l’aperçu suit l’horloge du panneau', async ({ page }) => {
    const devices = makeDevices()
    // Lecture en pause à 450 ms → segment bleu (400–600 ms).
    devices.display!.playback = { started_at: NOW.toISOString(), paused_at_ms: 450, duration_ms: 800 }
    const backend = await mockBackend(page, { devices, preview: SYNC_MP4 })
    await page.goto('/')
    await expect.poll(() => ledColor(page), { timeout: 10_000 }).toBe('bleu')

    // Saut publié par le panneau à 650 ms → segment jaune.
    devices.display!.playback = { started_at: NOW.toISOString(), paused_at_ms: 650, duration_ms: 800 }
    backend.push({ type: 'display_state', display: devices.display })
    await expect.poll(() => ledColor(page), { timeout: 10_000 }).toBe('jaune')

    // La barre de progression pilote aussi la vidéo de l'aperçu (frame rouge à 100 ms).
    await page.getByTestId('seek-slider').fill('100')
    await expect.poll(() => ledColor(page), { timeout: 10_000 }).toBe('rouge')
  })
})

test.describe('Son de la vidéo', () => {
  const SON = readFileSync(new URL('./assets/son.m4a', import.meta.url))

  /** Vidéo avec son affichée (m3), lecture en pause à `pausedAt` ms. */
  async function videoWithSound(page: Page, pausedAt: number | null) {
    const { makeMedia } = await import('./fixtures')
    const media = makeMedia()
    media[2] = {
      ...media[2],
      name: 'clip.mp4',
      file: 'm3.mp4',
      frame_count: 50,
      video: { width: 128, height: 96, frame_count: 50, audio: true },
    }
    const devices = makeDevices()
    devices.display!.playback = {
      started_at: new Date(Date.now() - 500).toISOString(),
      paused_at_ms: pausedAt,
      duration_ms: 2000,
    }
    devices.display!.server_time = new Date().toISOString()
    return mockBackend(page, { media, devices, audio: SON })
  }

  const audioTime = (page: Page) =>
    page.getByTestId('sound-audio').evaluate((el) => (el as HTMLAudioElement).currentTime)

  test('absent pour un média sans bande son', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/')
    await expect(page.getByTestId('panel-card')).toBeVisible()
    await expect(page.getByTestId('video-sound')).toHaveCount(0)
  })

  test('coupé par défaut, activé au clic et calé sur l’horloge du panneau', async ({ page }) => {
    const backend = await videoWithSound(page, 1200)
    await page.goto('/')
    const toggle = page.getByTestId('sound-toggle')
    await expect(toggle).toHaveAccessibleName('Activer le son')
    await expect(page.getByTestId('sound-level')).toHaveText('Son coupé')
    await expect(toggle).toHaveAttribute('aria-pressed', 'false')
    await expect(page.getByTestId('sound-volume')).toBeDisabled()
    expect(await layoutProblems(page)).toEqual([])

    await toggle.click()
    await expect(toggle).toHaveAttribute('aria-pressed', 'true')
    await expect(toggle).toHaveAccessibleName('Couper le son')
    await expect(page.getByTestId('sound-level')).toHaveText('80 %')
    expect(backend.requests.some((r) => r.path.endsWith('/audio'))).toBe(true)
    // Panneau en pause à 1,2 s : la piste est en pause au même endroit.
    await expect.poll(() => audioTime(page), { timeout: 10_000 }).toBeCloseTo(1.2, 1)
    expect(await page.getByTestId('sound-audio').evaluate((el) => (el as HTMLAudioElement).paused)).toBe(true)

    // Saut publié par le panneau : la piste suit.
    backend.devices.display!.playback = { ...backend.devices.display!.playback!, paused_at_ms: 400 }
    backend.push({ type: 'display_state', display: backend.devices.display })
    await expect.poll(() => audioTime(page), { timeout: 10_000 }).toBeCloseTo(0.4, 1)

    // Volume appliqué à la piste et réglages gardés au rechargement.
    await page.getByTestId('sound-volume').fill('30')
    await expect.poll(() => page.getByTestId('sound-audio').evaluate((el) => (el as HTMLAudioElement).volume)).toBeCloseTo(0.3)
    await page.reload()
    await expect(page.getByTestId('sound-toggle')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByTestId('sound-volume')).toHaveValue('30')
  })

  test('joue pendant la lecture du panneau', async ({ page }) => {
    await videoWithSound(page, null)
    await page.goto('/')
    await page.getByTestId('sound-toggle').click()
    await expect
      .poll(() => page.getByTestId('sound-audio').evaluate((el) => (el as HTMLAudioElement).paused), { timeout: 10_000 })
      .toBe(false)
  })

  test('bitcrush paramétrable depuis le panneau', async ({ page }) => {
    await videoWithSound(page, 1200)
    await page.goto('/')
    await page.getByTestId('sound-toggle').click()
    const src = () => page.getByTestId('sound-audio').getAttribute('src')
    await expect.poll(src).toMatch(/\/audio$/)
    await expect(page.getByTestId('bitcrush-bits')).toHaveCount(0)

    await page.getByRole('switch', { name: 'Bitcrush' }).click()
    await expect.poll(src).toContain('/bitcrush_audio?bits=8&downsample=4')
    await expect(page.getByTestId('bitcrush-bits')).toBeVisible()

    await page.getByTestId('bitcrush-bits').fill('4')
    await page.getByTestId('bitcrush-downsample').fill('8')
    // Les curseurs sont regroupés : un seul calcul après leur arrêt.
    await expect.poll(src, { timeout: 10_000 }).toContain('/bitcrush_audio?bits=4&downsample=8')

    // Réglages gardés au rechargement : la source bitcrush est demandée directement.
    await page.reload()
    await expect(page.getByTestId('bitcrush-bits')).toHaveValue('4')
    await expect.poll(src).toContain('/bitcrush_audio?bits=4&downsample=8')
  })
})

import { readFileSync } from 'node:fs'
import { writeFile } from 'node:fs/promises'
import type { Page } from '@playwright/test'
import { test, expect, mockBackend, makeDevices, NOW, waitForMatrix } from './fixtures'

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

  test('un fichier de plus de 50 Mo est refusé sans être envoyé', async ({ page }, info) => {
    const backend = await mockBackend(page)
    await page.goto('/')
    // Playwright refuse les tampons de plus de 50 Mo : on passe par un fichier.
    const file = info.outputPath('enorme.gif')
    await writeFile(file, Buffer.alloc(50 * 1024 * 1024 + 1))
    await page.getByTestId('upload-input').setInputFiles(file)
    await expect(page.getByTestId('error-banner')).toContainText('enorme.gif')
    expect(backend.requests.filter((r) => r.path === '/media')).toHaveLength(0)
  })
})

test.describe('Synchronisation aperçu / panneau', () => {
  const SYNC_GIF = { body: readFileSync(new URL('./assets/sync.gif', import.meta.url)), contentType: 'image/gif' }

  /** Couleur dominante de la LED centrale de l'aperçu (frames : rouge, vert, bleu, jaune). */
  const centerColor = (page: Page) =>
    page.evaluate(() => {
      const canvas = document.querySelector<HTMLCanvasElement>('[data-testid="led-canvas"]')!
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
    devices.display!.playback = { started_at: new Date(NOW.getTime() - 450).toISOString(), paused_at_ms: null }
    const backend = await mockBackend(page, { devices, preview: SYNC_GIF })
    await page.goto('/')
    await expect.poll(() => centerColor(page)).toBe('bleu')

    // Pause publiée par le panneau à 650 ms : frame 4 (jaune), figée.
    devices.display!.playback = { started_at: devices.display!.playback.started_at, paused_at_ms: 650 }
    devices.display!.paused = true
    backend.push({ type: 'display_state', display: devices.display })
    await expect.poll(() => centerColor(page)).toBe('jaune')

    // Nouveau départ de l'animation sur le panneau : retour à la frame 1.
    devices.display!.playback = { started_at: NOW.toISOString(), paused_at_ms: null }
    devices.display!.paused = false
    backend.push({ type: 'display_state', display: devices.display })
    await expect.poll(() => centerColor(page)).toBe('rouge')
  })

  test('l’écart d’horloge entre serveur et navigateur est corrigé', async ({ page }) => {
    const devices = makeDevices()
    // Serveur en avance de 10 s sur le navigateur : son « maintenant » est NOW + 10 s.
    const serverNow = NOW.getTime() + 10_000
    devices.display!.server_time = new Date(serverNow).toISOString()
    devices.display!.playback = { started_at: new Date(serverNow - 250).toISOString(), paused_at_ms: null }
    await mockBackend(page, { devices, preview: SYNC_GIF })
    await page.goto('/')
    // 250 ms écoulées côté serveur → frame 2 (vert), malgré l'écart de 10 s.
    await expect.poll(() => centerColor(page)).toBe('vert')
  })
})

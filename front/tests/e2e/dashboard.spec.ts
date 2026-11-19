import { test, expect, mockBackend, makeDevices, waitForMatrix } from './fixtures'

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

  test('les événements /ws/app mettent l’écran à jour (télécommande)', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/')
    await expect(page.getByTestId('current-media')).toHaveText('halteroman.gif')

    const devices = makeDevices()
    devices.display!.current_media = 'm4'
    devices.display!.brightness = 0.3
    devices.display!.options.color_mode = 'GRAYSCALE'
    backend.push({ type: 'state', ...devices })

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

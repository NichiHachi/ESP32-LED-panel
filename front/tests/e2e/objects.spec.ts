import { test, expect, mockBackend, makeDevices, NOW } from './fixtures'

test.describe('Page Objets', () => {
  test('fiches du panneau et de la télécommande', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/objets')

    const panel = page.getByTestId('device-display')
    await expect(panel.getByRole('heading', { name: 'Panneau LED' })).toBeVisible()
    await expect(panel).toContainText('Afficheur · ESP32-S3-DevKitC-1')
    for (const text of [
      'panel-A1B2C3',
      '192.168.1.42',
      'display 1.2.0 (sum2030-2x32x32)',
      '64 × 32 (2 dalles 32×32 chaînées)',
      'SUM2030 · 290 Hz',
      '-58 dBm',
      '2 h 14 min',
      'halteroman.gif',
    ]) {
      await expect(panel).toContainText(text)
    }

    const remote = page.getByTestId('device-remote')
    await expect(remote).toContainText('ESP32-DevKitC · 6 boutons + potentiomètre')
    await expect(remote).toContainText('remote-7F3A21')
    await expect(remote).toContainText('remote 1.0.0')
    await expect(page.getByTestId('last-action')).toHaveText('Dernière action : « Suivante » il y a 12 s')
    await expect(page.locator('[data-action="next"]')).toHaveClass(/is-active/)
    await expect(page.locator('[data-action="prev"]')).not.toHaveClass(/is-active/)
  })

  test('journal d’activité', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/objets')
    const entries = page.getByTestId('journal-entry')
    await expect(entries).toHaveCount(6)
    await expect(entries.first()).toContainText('14:32:08')
    await expect(entries.first()).toContainText('Télécommande')
    await expect(entries.first()).toContainText('Suivante → halteroman.gif (3/12)')
    await expect(entries.nth(4).locator('.source')).toHaveCSS('color', 'rgb(31, 157, 85)')
  })

  test('une action de la télécommande arrive en temps réel', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/objets')
    await expect(page.getByTestId('journal-entry')).toHaveCount(6)

    const devices = makeDevices()
    devices.remote!.last_action = 'toggle_flip_h'
    devices.remote!.last_action_at = NOW.toISOString()
    backend.push({ type: 'state', ...devices })
    backend.push({
      type: 'journal',
      entry: { at: NOW.toISOString(), source: 'remote', kind: 'action', message: 'Miroir horizontal activé' },
    })

    await expect(page.locator('[data-action="toggle_flip_h"]')).toHaveClass(/is-active/)
    await expect(page.getByTestId('last-action')).toHaveText('Dernière action : « Miroir H » il y a 0 s')
    await expect(page.getByTestId('journal-entry')).toHaveCount(7)
    await expect(page.getByTestId('journal-entry').first()).toContainText('Miroir horizontal activé')
  })

  test('actions : identifier, renommer, redémarrer, tester', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/objets')

    await page.getByTestId('btn-identify').click()
    await backend.waitForRequest('POST', '/display/identify')

    page.once('dialog', (d) => d.accept('Panneau Salon'))
    await page.getByTestId('btn-rename-display').click()
    expect((await backend.waitForRequest('PATCH', '/devices/panel-A1B2C3')).body).toEqual({ name: 'Panneau Salon' })
    await expect(page.getByTestId('device-display').getByRole('heading')).toHaveText('Panneau Salon')

    page.once('dialog', (d) => d.accept())
    await page.getByTestId('btn-restart').click()
    await backend.waitForRequest('POST', '/display/restart')

    await page.getByTestId('btn-test-mode').click()
    expect((await backend.waitForRequest('PUT', '/remote/test-mode')).body).toEqual({ enabled: true })
    await expect(page.getByTestId('btn-test-mode')).toHaveText('Arrêter le test')
  })
})

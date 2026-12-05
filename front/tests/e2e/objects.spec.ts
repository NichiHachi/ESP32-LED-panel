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
      'display 2.0.0',
      '64 × 32 (2 dalles 32×32 chaînées)',
      'SUM2030 · 290 Hz',
      '39 / 63',
      'Connecté depuis',
      '2 h 14 min',
      'halteroman.gif',
    ]) {
      await expect(panel).toContainText(text)
    }

    const remote = page.getByTestId('device-remote')
    await expect(remote).toContainText('ESP32-DevKitC · 6 boutons + potentiomètre')
    await expect(remote).toContainText('remote-7F3A21')
    await expect(remote).toContainText('remote 1.0.0')
    await expect(remote).toContainText('3 h 0 min')
    await expect(page.getByTestId('last-action')).toHaveText('Dernière action : « Suivante » il y a 12 s')
    await expect(page.locator('[data-action="next"]')).toHaveClass(/is-active/)
    await expect(page.locator('[data-action="prev"]')).not.toHaveClass(/is-active/)
  })

  test('journal d’activité rejoué par /ws/app', async ({ page }) => {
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

    backend.push({
      type: 'journal',
      entry: { at: NOW.toISOString(), source: 'remote', kind: 'action', message: 'Miroir horizontal activé', action: 'toggle_flip_h' },
    })

    await expect(page.locator('[data-action="toggle_flip_h"]')).toHaveClass(/is-active/)
    await expect(page.getByTestId('last-action')).toHaveText('Dernière action : « Miroir H » il y a 0 s')
    await expect(page.getByTestId('journal-entry')).toHaveCount(7)
    await expect(page.getByTestId('journal-entry').first()).toContainText('Miroir horizontal activé')
  })

  test('télécommande déconnectée puis reconnectée', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/objets')
    await expect(page.getByTestId('pill-remote')).toHaveAttribute('data-online', 'true')

    const devices = makeDevices()
    devices.remote!.online = false
    devices.remote!.last_seen = NOW.toISOString()
    backend.push({ type: 'device_offline', kind: 'remote', id: devices.remote!.id, device: devices.remote! })
    await expect(page.getByTestId('pill-remote')).toHaveAttribute('data-online', 'false')
    await expect(page.getByTestId('device-remote')).toContainText('Vue pour la dernière fois')

    devices.remote!.online = true
    backend.push({ type: 'device_online', kind: 'remote', device: devices.remote! })
    await expect(page.getByTestId('pill-remote')).toHaveAttribute('data-online', 'true')
  })

  test('pas d’actions hors conception sur les fiches', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/objets')
    await expect(page.getByTestId('device-display')).toBeVisible()
    await expect(page.getByRole('button', { name: /Identifier|Renommer|Redémarrer|Tester/ })).toHaveCount(0)
  })
})

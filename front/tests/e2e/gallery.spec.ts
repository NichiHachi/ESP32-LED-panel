import { test, expect, mockBackend } from './fixtures'

test.describe('Page Galerie', () => {
  test('liste, tri, renommage et suppression', async ({ page }) => {
    const backend = await mockBackend(page)
    await page.goto('/galerie')

    const tiles = page.getByTestId('media-tile')
    await expect(tiles).toHaveCount(12)
    await expect(tiles.first()).toContainText('chat.gif')

    await page.getByTestId('gallery-sort').selectOption('name')
    await expect(tiles.first()).toContainText('chat.gif')
    await expect(tiles.nth(1)).toContainText('coeur.png')

    await page.getByTestId('gallery-sort').selectOption('recent')
    await expect(tiles.first()).toContainText('vague.gif')

    page.once('dialog', (d) => d.accept('vagues.gif'))
    await tiles.first().getByTestId('btn-rename-media').click()
    expect((await backend.waitForRequest('PATCH', '/media/m12')).body).toEqual({ name: 'vagues.gif' })
    await expect(tiles.first()).toContainText('vagues.gif')

    page.once('dialog', (d) => d.accept())
    await tiles.first().getByTestId('btn-delete-media').click()
    await backend.waitForRequest('DELETE', '/media/m12')
    await expect(tiles).toHaveCount(11)
  })

  test('l’onglet actif suit la route', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/')
    await page.getByRole('link', { name: 'Tout voir →' }).click()
    await expect(page).toHaveURL(/\/galerie$/)
    await expect(page.getByRole('link', { name: 'Galerie' })).toHaveClass(/is-active/)
    await page.getByRole('link', { name: 'Objets' }).click()
    await expect(page.getByRole('link', { name: 'Objets' })).toHaveClass(/is-active/)
    await expect(page).toHaveTitle('Objets · LED Panel')
  })
})

test.describe('Serveur injoignable', () => {
  test('bandeau d’erreur et objets hors ligne', async ({ page }) => {
    await mockBackend(page, { offline: true })
    await page.goto('/')
    await expect(page.getByTestId('server-banner')).toBeVisible()
    await expect(page.getByTestId('pill-display')).toHaveAttribute('data-online', 'false')
    await expect(page.getByTestId('pill-remote')).toHaveAttribute('data-online', 'false')
    await expect(page.getByTestId('btn-next')).toBeDisabled()
  })
})

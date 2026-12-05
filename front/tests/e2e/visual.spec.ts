import { test, expect, mockBackend, waitForImages, waitForMatrix } from './fixtures'

// Captures de référence (régression visuelle). Régénérer avec `npm run test:e2e:update`
// après un changement de style volontaire.
test.describe('Régression visuelle', () => {
  test('tableau de bord', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/')
    await waitForMatrix(page)
    await waitForImages(page)
    await expect(page).toHaveScreenshot('tableau-de-bord.png', { fullPage: true })
  })

  test('objets', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/objets')
    await expect(page.getByTestId('journal-entry')).toHaveCount(6)
    await expect(page).toHaveScreenshot('objets.png', { fullPage: true })
  })

  test('galerie', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/galerie')
    await expect(page.getByTestId('media-tile')).toHaveCount(12)
    await waitForImages(page)
    await expect(page).toHaveScreenshot('galerie.png', { fullPage: true })
  })

  test('connexion', async ({ page }) => {
    await mockBackend(page, { loggedIn: false })
    await page.goto('/connexion')
    await expect(page.getByTestId('login-form')).toBeVisible()
    await expect(page).toHaveScreenshot('connexion.png', { fullPage: true })
  })

  test('utilisateurs', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/utilisateurs')
    await expect(page.getByTestId('user-row')).toHaveCount(1)
    await expect(page).toHaveScreenshot('utilisateurs.png', { fullPage: true })
  })
})

import { test, expect, mockBackend, waitForImages, waitForMatrix } from './fixtures'
import { layoutProblems } from './layout'

const PAGES = [
  { path: '/', name: 'Tableau de bord' },
  { path: '/galerie', name: 'Galerie' },
  { path: '/objets', name: 'Objets' },
]

test.describe('Mise en page : aucun débordement ni chevauchement', () => {
  for (const { path, name } of PAGES) {
    test(`${name} (${path})`, async ({ page }) => {
      await mockBackend(page)
      await page.goto(path)
      await expect(page.getByTestId('pill-display')).toHaveAttribute('data-online', 'true')
      if (path === '/') await waitForMatrix(page)
      await waitForImages(page)
      expect(await layoutProblems(page)).toEqual([])
    })
  }

  test('Tableau de bord avec panneau hors ligne', async ({ page }) => {
    const devices = (await import('./fixtures')).makeDevices()
    devices.display!.online = false
    devices.remote!.online = false
    await mockBackend(page, { devices })
    await page.goto('/')
    await expect(page.getByTestId('pill-display')).toHaveAttribute('data-online', 'false')
    expect(await layoutProblems(page)).toEqual([])
  })

  test('Noms de médias très longs', async ({ page }) => {
    const { makeMedia } = await import('./fixtures')
    const media = makeMedia()
    media[2].name = 'une-animation-avec-un-nom-vraiment-tres-tres-long-pour-tester.gif'
    await mockBackend(page, { media })
    await page.goto('/')
    await waitForMatrix(page)
    const problems = await layoutProblems(page)
    // Le nom long est tronqué volontairement par une ellipse : c'est le seul écart toléré.
    expect(problems.filter((p) => !p.startsWith('Texte tronqué par ellipse'))).toEqual([])
  })
})

test.describe('Tokens de la maquette', () => {
  test('couleurs, rayons et typographie', async ({ page }) => {
    await mockBackend(page)
    await page.goto('/')
    await expect(page.getByTestId('pill-display')).toHaveAttribute('data-online', 'true')

    await expect(page.locator('body')).toHaveCSS('background-color', 'rgb(244, 245, 250)')
    await expect(page.locator('body')).toHaveCSS('font-family', /Segoe UI/)
    await expect(page.locator('body')).toHaveCSS('color', 'rgb(29, 31, 43)')

    const card = page.getByTestId('panel-card')
    await expect(card).toHaveCSS('background-color', 'rgb(255, 255, 255)')
    await expect(card).toHaveCSS('border-radius', '14px')
    await expect(card).toHaveCSS('border-top-color', 'rgb(227, 229, 238)')

    await expect(page.getByTestId('btn-pause')).toHaveCSS('background-color', 'rgb(91, 75, 219)')
    await expect(page.getByTestId('btn-pause')).toHaveCSS('color', 'rgb(255, 255, 255)')
    await expect(page.getByTestId('btn-next')).toHaveCSS('border-top-color', 'rgb(91, 75, 219)')
    await expect(page.getByTestId('btn-next')).toHaveCSS('background-color', 'rgb(255, 255, 255)')

    await expect(page.locator('.tab.is-active')).toHaveCSS('background-color', 'rgb(236, 234, 253)')
    await expect(page.locator('.tab.is-active')).toHaveCSS('color', 'rgb(91, 75, 219)')

    const pill = page.getByTestId('pill-display')
    await expect(pill).toHaveCSS('background-color', 'rgb(232, 246, 238)')
    await expect(pill).toHaveCSS('color', 'rgb(31, 157, 85)')
    await expect(pill).toHaveCSS('border-radius', '14px')

    await expect(page.locator('[data-testid="color-mode"] .segment.is-active')).toHaveCSS('color', 'rgb(91, 75, 219)')
    await expect(page.locator('[data-testid="flip-v"] .switch')).toHaveCSS('background-color', 'rgb(91, 75, 219)')
    await expect(page.locator('[data-testid="flip-h"] .switch')).toHaveCSS('background-color', 'rgb(212, 214, 226)')
  })
})

test.describe('Grille du tableau de bord (desktop)', () => {
  test('proportions de la maquette', async ({ page }, info) => {
    test.skip(info.project.name !== 'desktop', 'grille 2 colonnes uniquement sur desktop')
    await mockBackend(page)
    await page.goto('/')
    await expect(page.getByTestId('pill-display')).toHaveAttribute('data-online', 'true')

    const header = await page.locator('header.header').boundingBox()
    expect(header!.height).toBe(64)

    const panel = (await page.getByTestId('panel-card').boundingBox())!
    const settings = (await page.getByTestId('settings-card').boundingBox())!
    const gallery = (await page.getByTestId('gallery-strip').boundingBox())!

    // Colonnes 860 / 532 de la maquette, écart de 20 px, marges de 24 px.
    expect(panel.x).toBeCloseTo(24, 0)
    expect(settings.x - (panel.x + panel.width)).toBeCloseTo(20, 0)
    expect(panel.width / settings.width).toBeCloseTo(860 / 532, 1)
    expect(1440 - (settings.x + settings.width)).toBeCloseTo(24, 0)

    // Cartes alignées en haut et de même hauteur, galerie sur toute la largeur.
    expect(panel.y).toBe(settings.y)
    expect(panel.height).toBeCloseTo(settings.height, 0)
    expect(gallery.x).toBeCloseTo(panel.x, 0)
    expect(gallery.width).toBeCloseTo(settings.x + settings.width - panel.x, 0)
    expect(gallery.y - (panel.y + panel.height)).toBeCloseTo(20, 0)

    // L'aperçu LED respecte le ratio 2:1 de la matrice 64×32.
    const canvas = (await page.getByTestId('led-canvas').boundingBox())!
    expect(canvas.width / canvas.height).toBeCloseTo(2, 1)
  })
})

test.describe('Responsive', () => {
  test('une seule colonne sur mobile', async ({ page }, info) => {
    test.skip(info.project.name !== 'mobile', 'mobile uniquement')
    await mockBackend(page)
    await page.goto('/')
    await expect(page.getByTestId('pill-display')).toHaveAttribute('data-online', 'true')
    const panel = (await page.getByTestId('panel-card').boundingBox())!
    const settings = (await page.getByTestId('settings-card').boundingBox())!
    expect(settings.y).toBeGreaterThan(panel.y + panel.height)
    expect(panel.x).toBeCloseTo(16, 0)
    expect(panel.width).toBeCloseTo(390 - 32, 0)
    // Les pastilles passent en libellé court.
    await expect(page.getByTestId('pill-display')).toContainText('Panneau')
    await expect(page.getByTestId('pill-display').locator('.label')).toBeHidden()
  })
})

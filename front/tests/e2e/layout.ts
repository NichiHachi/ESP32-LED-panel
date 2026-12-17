import type { Page } from '@playwright/test'

/**
 * Contrôles génériques de mise en page, exécutés dans la page :
 * - pas de défilement horizontal de la page ;
 * - aucun texte hors de sa carte (ou de l'en-tête) ;
 * - aucun texte coupé sans ellipse volontaire ;
 * - aucun chevauchement entre deux textes ou entre deux contrôles ;
 * - le bandeau défilant de la galerie ne coupe pas ses vignettes verticalement.
 * Renvoie la liste des problèmes (vide si tout va bien).
 */
export function layoutProblems(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const problems: string[] = []
    const TOL = 1

    const doc = document.documentElement
    if (doc.scrollWidth > window.innerWidth + TOL) {
      problems.push(`Défilement horizontal de la page : ${doc.scrollWidth}px > ${window.innerWidth}px`)
    }

    const describe = (el: Element) => {
      const id = el.getAttribute('data-testid')
      const cls = el.className && typeof el.className === 'string' ? `.${el.className.trim().split(/\s+/).join('.')}` : ''
      return `${el.tagName.toLowerCase()}${id ? `[data-testid=${id}]` : ''}${cls}`
    }
    const area = (a: DOMRect, b: DOMRect) =>
      Math.max(0, Math.min(a.right, b.right) - Math.max(a.left, b.left)) *
      Math.max(0, Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top))
    const visible = (el: Element) => el.checkVisibility({ opacityProperty: false, visibilityProperty: true })
    /** Partie réellement visible d'un rectangle : on le coupe par les ancêtres en overflow non visible. */
    const clip = (rect: DOMRect, from: Element, until: Element): DOMRect | null => {
      let { left, top, right, bottom } = rect
      for (let el: Element | null = from; el && el !== until; el = el.parentElement) {
        const style = getComputedStyle(el)
        if (style.overflowX !== 'visible' || style.overflowY !== 'visible') {
          const r = el.getBoundingClientRect()
          if (style.overflowX !== 'visible') {
            left = Math.max(left, r.left)
            right = Math.min(right, r.right)
          }
          if (style.overflowY !== 'visible') {
            top = Math.max(top, r.top)
            bottom = Math.min(bottom, r.bottom)
          }
        }
      }
      return right - left >= 1 && bottom - top >= 1 ? new DOMRect(left, top, right - left, bottom - top) : null
    }

    const containers = Array.from(document.querySelectorAll('.card, header.header'))
    for (const box of containers) {
      if (!visible(box)) continue
      const br = box.getBoundingClientRect()
      const label = describe(box)

      // --- textes -----------------------------------------------------------
      const texts: { rect: DOMRect; el: Element; text: string }[] = []
      const walker = document.createTreeWalker(box, NodeFilter.SHOW_TEXT)
      while (walker.nextNode()) {
        const node = walker.currentNode as Text
        const text = node.textContent?.trim()
        const el = node.parentElement
        if (!text || !el || !visible(el)) continue
        if (el.closest('select, .visually-hidden, [data-scroll-x]')) continue
        const range = document.createRange()
        range.selectNodeContents(node)
        for (const raw of Array.from(range.getClientRects())) {
          const rect = clip(raw, el, box)
          if (rect) texts.push({ rect, el, text })
        }
      }
      for (const t of texts) {
        const r = t.rect
        if (r.left < br.left - TOL || r.right > br.right + TOL || r.top < br.top - TOL || r.bottom > br.bottom + TOL) {
          problems.push(`${label} : texte « ${t.text} » déborde du conteneur`)
        }
      }
      for (let i = 0; i < texts.length; i++) {
        for (let j = i + 1; j < texts.length; j++) {
          const a = texts[i]
          const b = texts[j]
          if (a.el === b.el || a.el.contains(b.el) || b.el.contains(a.el)) continue
          if (area(a.rect, b.rect) > 4) problems.push(`${label} : « ${a.text} » chevauche « ${b.text} »`)
        }
      }

      // --- contrôles ----------------------------------------------------------
      const controls = Array.from(
        box.querySelectorAll('button, input:not(.visually-hidden), select, canvas, a, [role="switch"]'),
      ).filter((el) => visible(el) && !el.closest('[data-scroll-x]'))
      for (let i = 0; i < controls.length; i++) {
        for (let j = i + 1; j < controls.length; j++) {
          const a = controls[i]
          const b = controls[j]
          if (a.contains(b) || b.contains(a)) continue
          if (area(a.getBoundingClientRect(), b.getBoundingClientRect()) > 4) {
            problems.push(`${label} : ${describe(a)} chevauche ${describe(b)}`)
          }
        }
        const r = controls[i].getBoundingClientRect()
        if (r.right > br.right + TOL || r.left < br.left - TOL) {
          problems.push(`${label} : ${describe(controls[i])} déborde horizontalement`)
        }
      }

      // --- bandeaux défilants ----------------------------------------------------
      for (const scroller of Array.from(box.querySelectorAll('[data-scroll-x]'))) {
        const sr = scroller.getBoundingClientRect()
        if (sr.right > br.right + TOL || sr.left < br.left - TOL) problems.push(`${label} : bandeau défilant hors carte`)
        if (scroller.scrollHeight > scroller.clientHeight + TOL) {
          problems.push(`${label} : bandeau défilant coupé verticalement (${scroller.scrollHeight} > ${scroller.clientHeight})`)
        }
      }
    }

    // --- texte coupé sans ellipse ----------------------------------------------------
    for (const el of Array.from(document.querySelectorAll('header *, main *'))) {
      if (!visible(el) || el.closest('[data-scroll-x], select, .visually-hidden')) continue
      const style = getComputedStyle(el)
      const clips = style.overflowX === 'hidden' || style.overflowX === 'clip'
      if (!clips || style.textOverflow === 'ellipsis') continue
      if (!el.textContent?.trim()) continue
      if (el.scrollWidth > el.clientWidth + TOL) problems.push(`Texte coupé dans ${describe(el)} : « ${el.textContent.trim()} »`)
    }

    // --- ellipses actives : on les signale aussi (le texte doit tenir à ces tailles) ---
    for (const el of Array.from(document.querySelectorAll('main *, header *'))) {
      if (!visible(el) || el.closest('[data-scroll-x], .visually-hidden, select, input')) continue
      const style = getComputedStyle(el)
      if (style.textOverflow === 'ellipsis' && el.scrollWidth > el.clientWidth + TOL) {
        problems.push(`Texte tronqué par ellipse dans ${describe(el)} : « ${el.textContent?.trim()} »`)
      }
    }

    return [...new Set(problems)]
  })
}

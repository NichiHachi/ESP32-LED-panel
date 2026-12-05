# Front — LED Panel

Application web (Vue 3 + TypeScript + Vite + Pinia) de pilotage du panneau LED et de sa télécommande, réalisée d'après les maquettes de [docs/maquettes/](../docs/maquettes/).

## Lancer

```bash
npm install
npm run dev        # http://localhost:5173, /api et /ws relayés vers http://localhost:18080
npm run build      # vérification des types + build dans dist/
```

Autre adresse de back : `BACKEND_URL=http://192.168.1.97:18080 npm run dev`.

## Tests (Playwright)

```bash
npm run test:e2e           # toute la suite (desktop 1440, tablette 900, mobile 390)
npm run test:e2e:update    # régénère les captures de référence après un changement de style voulu
npm run test:e2e:report    # rapport HTML
```

Les tests utilisent le **Chrome installé** (`channel: 'chrome'`) : aucun navigateur à télécharger. Le back n'est pas nécessaire, car REST et WebSocket sont simulés avec les données de la maquette (voir [tests/e2e/fixtures.ts](tests/e2e/fixtures.ts)).

| Fichier | Ce qui est vérifié |
|---|---|
| `css.spec.ts` | Sur chaque page et chaque taille d'écran : pas de défilement horizontal, aucun texte hors de sa carte, aucun chevauchement de textes ou de contrôles, aucun texte coupé ([tests/e2e/layout.ts](tests/e2e/layout.ts)). Couleurs, rayons et police de la maquette. Proportions de la grille desktop (860/532, marges 24 px, espacement 20 px), ratio 2:1 de la matrice, passage en une colonne sur mobile. |
| `dashboard.spec.ts` | Affichage de l'état, commandes ◀ ▶ ⏸, réglages, luminosité, réinitialisation, lecture d'une vignette, import, mises à jour temps réel, panneau hors ligne. |
| `objects.spec.ts` | Fiches des objets, journal rejoué, action de la télécommande reçue en direct, déconnexion et reconnexion. |
| `gallery.spec.ts` | Tri, suppression, navigation, serveur injoignable. |
| `visual.spec.ts` | Captures de référence pleine page (desktop + mobile). |

Les captures de référence dépendent de l'OS (suffixe `-win32`) : il faut les régénérer sur une autre plateforme.

## API du back

Le front suit strictement la conception ([docs/conception.md](../docs/conception.md) §4.5). Le détail des routes et des messages se trouve dans [back/README.md](../back/README.md) :

- REST : `/api/devices`, `/api/display/{options,brightness,play,command}`, `/api/media` (+ `/{id}`, `/thumbnail`, `/preview`) ;
- `/ws/app` : rejoue le journal à la connexion, puis pousse `device_online`, `device_offline`, `display_state` et `journal` ;
- l'aperçu de la matrice est le PNG ou GIF de `/preview`. Les GIF sont décodés image par image avec `ImageDecoder` (WebCodecs) quand le navigateur le permet ;
- la luminosité est la valeur matérielle `hw_brightness` (0..63), affichée en %.

Les types exacts sont dans [src/types.ts](src/types.ts).

## Structure

```
src/
  api/client.ts         appels REST + URL du WebSocket
  stores/app.ts         état (Pinia), /ws/app, actions optimistes
  views/                Tableau de bord, Galerie, Objets
  components/           cartes et contrôles (LedMatrix = aperçu canvas)
  styles/main.css       tokens de la maquette
tests/e2e/              Playwright
```

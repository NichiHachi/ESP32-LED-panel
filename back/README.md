# Back — esp-led-manager

Serveur Rust (Axum) du projet, conforme à [docs/conception.md](../docs/conception.md) §4.3 à §4.5 :

- état du panneau et de la télécommande, persisté dans `data/state.json` ;
- galerie de médias dans `data/media/` (fichiers, vignettes, `index.json`) ;
- conversion des images à la taille annoncée par le panneau, avec ses réglages ;
- WebSocket `/ws/device` pour les objets, `/ws/app` pour l'appli ;
- annonce mDNS `_ledpanel._tcp` ;
- service de l'appli web compilée (`../front/dist`).

## Lancer

```bash
cargo run --release      # http://0.0.0.0:18080
cargo test               # tests unitaires + intégration (faux panneau et fausse télécommande)
```

| Variable | Défaut | Rôle |
|---|---|---|
| `RUST_LOG` | `esp_led_manager=info` | Niveau de logs (`debug` : chaque frame envoyée) |
| `LED_DATA_DIR` | `data` | Dossier des données |
| `LED_FRONT_DIR` | `../front/dist` | Appli web servie (ignorée si absente) |
| `LED_ADVERTISE_IP` | auto | Adresse annoncée en mDNS (sinon : IPv4 privée d'un adaptateur physique) |
| `LED_FFMPEG` / `LED_FFPROBE` | `ffmpeg` / `ffprobe` | Outils utilisés pour importer les vidéos (doivent être dans le PATH) |

## API REST (§4.5)

| Méthode | Route | Corps / réponse |
|---|---|---|
| `GET` | `/api/auth/status` | Public : `{ "has_users": bool }` |
| `POST` | `/api/auth/setup` | Public, seulement sans aucun compte : `{ "username", "password" }` → premier compte + session |
| `POST` | `/api/auth/login` | Public : `{ "username", "password" }` → cookie `led_session` + `{ "token", "user" }` |
| `POST` | `/api/auth/logout` | Ferme la session (cookie expiré) |
| `GET` | `/api/auth/me` | `{ "username", "created_at" }` |
| `GET` / `POST` | `/api/users` | Liste / création d'un compte (3–32 caractères `[A-Za-z0-9_.-]`, mot de passe ≥ 6) |
| `DELETE` | `/api/users/{username}` | Supprime un compte (pas le sien) et ses sessions |
| `GET` | `/api/devices` | `{ display, remote }` (`null` si jamais connecté) |
| `GET` / `PUT` | `/api/display/options` | `RenderOptions` |
| `PUT` | `/api/display/brightness` | `{ "value": 0..1 }` → luminosité matérielle 0..63 |
| `POST` | `/api/display/play` | `{ "media_id": "…" }` |
| `POST` | `/api/display/command` | `{ "action": "prev" \| "next" \| "pause" \| "resume" \| "cycle_color_mode" \| "toggle_flip_h" \| "toggle_flip_v" \| "cycle_fit_mode" }` |
| `POST` | `/api/display/seek` | `{ "position_ms": … }` → la lecture saute à cette position (ramenée dans la boucle) ; `409` si le panneau est hors ligne |
| `GET` / `POST` | `/api/media` | Liste / import multipart (champ `image`, plusieurs fichiers, 400 Mo max chacun, reçus sur disque ; `413` si trop gros). Images, GIF et ZIP : réduits à 128 px, stockés en PNG/GIF. Vidéos (MP4, MOV, MKV…) : copie légère MP4 (128 px, 25 images/s, image clé par seconde), **sans limite de durée**, lue au fil de l'eau (champ `video` du média). Le son, s'il y en a, est extrait en AAC (`video.audio = true`) |
| `DELETE` | `/api/media/{id}` | — |
| `GET` | `/api/media/{id}/thumbnail` | PNG |
| `GET` | `/api/media/{id}/preview` | Rendu pour le panneau, réglages appliqués : PNG (image fixe), GIF (animation) ou MP4 (vidéo), mis en cache |
| `GET` | `/api/media/{id}/audio` | Bande son d'une vidéo (AAC, `Range` accepté pour les sauts) ; `404` sans son |
| `GET` | `/api/media/{id}/bitcrush_audio` | Bande son dégradée en WAV (`?bits=4..64&downsample=1..32` ; entier 16 bits jusqu'à 16 bits, flottant 32 bits au-delà), calculée une fois puis servie avec `Range` ; `404` sans son |
| `WS` | `/ws/app` | Rejoue le journal, puis `device_online`, `device_offline`, `display_state` (avec `playback` : début, pause et durée de l'animation), `journal` |

**Authentification** : toutes les routes sauf `/api/auth/status|setup|login|logout` et `/ws/device` exigent une session : cookie `led_session` (navigateur) ou `Authorization: Bearer <token>` (Postman, curl). Comptes dans `data/users.json` (mots de passe hachés Argon2), sessions de 30 jours dans `data/sessions.json`.

Erreurs : `400` (requête invalide), `401` (pas de session), `403` (premier compte déjà créé), `404` (introuvable), `409` (aucun panneau enregistré, galerie vide, nom d'utilisateur déjà pris, suppression de son propre compte).

## Protocole `/ws/device` (§4.4)

1. L'objet envoie `{"type":"hello","id":"panel-A1B2C3","kind":"display","fw":"2.0.0","caps":{"width":64,"height":32,"chain":2,"driver":"SUM2030","max_fps":233}}`. Pour la télécommande : `"kind":"remote"` et `"caps":{"buttons":6,"pot":true}`.
2. Le serveur répond `{"type":"welcome","brightness":48}`.
3. Panneau : frames binaires RGB888 (`width × height × 3` octets), chacune confirmée par `{"type":"ack"}`. La lecture suit une horloge (délais du GIF) : jusqu'à 4 frames peuvent être en transit sans ACK ; si le panneau prend du retard, le serveur saute des frames pour rester synchronisé. Réglage de luminosité : `{"type":"brightness","value":0..63}`.
4. Télécommande : `{"type":"input","action":"next"}`, `{"type":"input","action":"brightness","value":0.62}`.

Un objet qui n'envoie pas de `hello` dans les 10 s est déconnecté.

## Modules

| Fichier | Rôle |
|---|---|
| `models.rs` | Modèle de données (§4.3) |
| `state.rs` | `AppState`, sessions des objets, galerie, journal, persistance |
| `auth.rs` | Comptes, sessions utilisateur, middleware de protection, routes `/api/auth` et `/api/users` |
| `actions.rs` | Commandes, réglages, luminosité, lecture (communs à l'API et à la télécommande) |
| `gallery.rs` | Import et suppression de médias |
| `device_ws.rs` | `/ws/device` : hello, envoi des frames, ACK, télécommande |
| `api.rs` | Routes REST et `/ws/app` |
| `render.rs` · `processing.rs` · `media.rs` | Conversion, décodage, encodage PNG/GIF |
| `discovery.rs` | Annonce mDNS |
| `video.rs` | Vidéos via ffmpeg : copie légère à l'import, lecture à partir de n'importe quelle frame, aperçu MP4 |
| `feed.rs` | Flux vidéo d'un panneau : thread de lecture, conversion au fil de l'eau, bouclage sans coupure |

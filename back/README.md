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
| `GET` / `POST` | `/api/media` | Liste / import multipart (champ `image`, plusieurs fichiers, 50 Mo max chacun, réduits à 128 px à l'import) |
| `DELETE` | `/api/media/{id}` | — |
| `GET` | `/api/media/{id}/thumbnail` | PNG |
| `GET` | `/api/media/{id}/preview` | Rendu pour le panneau : PNG (image fixe) ou GIF animé |
| `WS` | `/ws/app` | Rejoue le journal, puis `device_online`, `device_offline`, `display_state`, `journal` |

**Authentification** : toutes les routes sauf `/api/auth/status|setup|login|logout` et `/ws/device` exigent une session : cookie `led_session` (navigateur) ou `Authorization: Bearer <token>` (Postman, curl). Comptes dans `data/users.json` (mots de passe hachés Argon2), sessions de 30 jours dans `data/sessions.json`.

Erreurs : `400` (requête invalide), `401` (pas de session), `403` (premier compte déjà créé), `404` (introuvable), `409` (aucun panneau enregistré, galerie vide, nom d'utilisateur déjà pris, suppression de son propre compte).

## Protocole `/ws/device` (§4.4)

1. L'objet envoie `{"type":"hello","id":"panel-A1B2C3","kind":"display","fw":"2.0.0","caps":{"width":64,"height":32,"chain":2,"driver":"SUM2030","max_fps":233}}`. Pour la télécommande : `"kind":"remote"` et `"caps":{"buttons":6,"pot":true}`.
2. Le serveur répond `{"type":"welcome","brightness":48}`.
3. Panneau : frames binaires RGB888 (`width × height × 3` octets), chacune confirmée par `{"type":"ack"}`. Une seule frame est en transit à la fois, et la suivante part une fois le délai de la frame écoulé (GIF). Réglage de luminosité : `{"type":"brightness","value":0..63}`.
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

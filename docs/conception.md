# Conception — ESP32 LED Panel

> Document de conception du projet : ce que fait l'objet, les services proposés, l'architecture de déploiement, le modèle logiciel, la maquette de l'application web, les scénarios d'usage et la liste du matériel.
>
> Fichiers associés :
> - [diagrammes/deploiement.puml](diagrammes/deploiement.puml) — diagramme de déploiement UML (PlantUML)
> - [maquettes/app-web-tableau-de-bord.svg](maquettes/app-web-tableau-de-bord.svg) — maquette : tableau de bord
> - [maquettes/app-web-objets.svg](maquettes/app-web-objets.svg) — maquette : objets connectés et journal

---

## 1. Ce que fait l'objet

Le système comprend **un panneau LED** et **une télécommande**. Les deux sont reliés à un **serveur local** et pilotés par une **application web**.

| Objet | Rôle | Matériel |
|---|---|---|
| **Panneau LED** (afficheur) | Affiche des images fixes et des GIF animés sur une matrice LED RGB de 64×32. Il ne fait aucun traitement d'image : il reçoit des frames prêtes à afficher (RGB888) et les pousse sur la dalle par DMA, avec un rafraîchissement d'environ 290 Hz. | ESP32-S3 + 2 dalles 32×32 chaînées |
| **Télécommande** | Contrôle physique du panneau sans ordinateur : faire défiler les images, régler la luminosité, changer le rendu. | ESP32 + 6 boutons + 1 potentiomètre |

Le **serveur** (Rust/Axum, sur un PC local) est le cerveau du système :
- il stocke la **galerie** de médias ;
- il **convertit** les images pour la matrice : redimensionnement, mode couleur, miroirs, rotation… ;
- il connaît l'**état** des objets : connectés ou non, média affiché, réglages en cours ;
- il **diffuse** les frames vers le panneau et relaie les actions de la télécommande.
## 2. Services proposés

### 2.1 Par l'application web

| Service | Description |
|---|---|
| État des objets | Panneau et télécommande en ligne / hors ligne, en temps réel. |
| Gestion de la galerie | Import d'images, GIF, ZIP ou vidéos MP4 (PNG, JPEG, GIF, WebP, ZIP, MP4 ; 400 Mo max par fichier), suppression, vignettes. Les vidéos sont converties à l'import (ffmpeg) en une copie légère (côté ≤ 128 px, 25 images/s, une image clé par seconde), sans limite de durée, puis lues au fil de l'eau. La bande son éventuelle est extraite à part (AAC) et peut être jouée par l'appli web, en phase avec le panneau (option « Son » propre à chaque appareil). |
| Affichage | Choisir un média de la galerie et l'envoyer sur le panneau. |
| Contrôle à distance | Image précédente / suivante, luminosité, mode couleur, ajustement, miroirs. Ce sont les mêmes actions que la télécommande. |
| Aperçu | Prévisualisation du rendu tel qu'il apparaît sur la matrice. |
| Réglages avancés | Contraste, gamma, rotation, couleur de fond. |
| Supervision | Infos techniques des objets (IP, firmware, Wi-Fi), bouton « Identifier », journal d'activité. |

### 2.2 Par la télécommande physique

| Commande | Action |
|---|---|
| Bouton **◀** | Image précédente de la galerie |
| Bouton **▶** | Image suivante de la galerie |
| **Potentiomètre** | Luminosité du panneau (0 – 100 %) |
| Bouton **Couleur** | Fait tourner les modes : `RGB888` → `RGB565` → `GRAYSCALE` → `RGB888`… |
| Bouton **Miroir H** | Active ou désactive le miroir horizontal |
| Bouton **Miroir V** | Active ou désactive le miroir vertical |
| Bouton **Fit** | Fait tourner les ajustements : `LETTERBOX` → `CROP` → `STRETCH` |

Toute action faite à la télécommande apparaît aussitôt dans l'application, et inversement : le serveur est la seule source de vérité.

## 3. Diagramme de déploiement

La version UML complète est dans [diagrammes/deploiement.puml](diagrammes/deploiement.puml). Pour l'afficher : extension VS Code *PlantUML*, ou plantuml.com.

```mermaid
flowchart LR
  subgraph CLIENT["💻 PC ou smartphone — navigateur"]
    SPA["App web Vue 3 (SPA)"]
  end

  subgraph PC["🖥️ PC local (Windows)"]
    direction TB
    SRV["esp-led-manager<br/>Rust / Axum :18080"]
    REST["API REST /api"]
    WSAPP["WS /ws/app"]
    WSDEV["WS /ws/device"]
    MDNS["mDNS _ledpanel._tcp"]
    DATA[("data/<br/>devices.json<br/>media/")]
    DIST["front/dist (statique)"]
    SRV --- REST & WSAPP & WSDEV & MDNS
    SRV --> DATA
    SRV --> DIST
  end

  ROUTER{{"Routeur Wi-Fi 2.4 GHz"}}

  subgraph DISP["🟪 Panneau LED — ESP32-S3-DevKitC-1"]
    FWD["firmware-display"]
    HUB["Adaptateur HUB75"]
    PAN["2× dalle 32×32 P6<br/>SUM2030 → 64×32"]
    FWD -->|"LCD_CAM i8080 + GDMA"| HUB --> PAN
  end

  subgraph REM["🟩 Télécommande — ESP32-DevKitC"]
    FWR["firmware-remote"]
    IO["6 boutons + potentiomètre"]
    IO -->|"GPIO + ADC1"| FWR
  end

  SPA -->|"HTTP/JSON"| REST
  SPA <-->|"WebSocket JSON"| WSAPP
  FWD <-->|"WebSocket : JSON + frames binaires"| WSDEV
  FWR -->|"WebSocket : événements JSON"| WSDEV
  FWD -.->|"découverte"| MDNS
  FWR -.->|"découverte"| MDNS

  CLIENT --- ROUTER
  PC --- ROUTER
  DISP --- ROUTER
  REM --- ROUTER
```

| Nœud | Logiciel déployé | Communication |
|---|---|---|
| PC ou smartphone | App web Vue 3, servie par le back (rien à installer) | HTTP + WebSocket vers le PC |
| PC local | `esp-led-manager` (binaire Rust), `front/dist`, dossier `data/` | Écoute sur `0.0.0.0:18080`, s'annonce en mDNS |
| Panneau LED | `firmware-display.bin` | Client WebSocket vers `/ws/device` |
| Télécommande | `firmware-remote.bin` | Client WebSocket vers `/ws/device` |

Le back sert aussi le front compilé : l'application s'ouvre sur `http://<ip-du-pc>:18080`, avec un seul port.

## 4. Modèle logiciel

### 4.1 Principes

1. **Deux objets distincts, un seul serveur** : le panneau et la télécommande se connectent au même endpoint `/ws/device`. Chacun se présente avec un message `hello` qui donne son type et ce qu'il sait faire. Le serveur sait ainsi à qui il parle.
2. **Identité automatique** : chaque objet se nomme `<type>-<6 derniers caractères hexadécimaux de la MAC>`, par exemple `panel-A1B2C3` ou `remote-7F3A21`. Pas d'ID à écrire dans le code.
3. **Capacités annoncées** : le panneau envoie sa taille (64×32) et son driver dans le `hello`. Le serveur convertit les images à la bonne résolution, sans config codée en dur. Si la dalle change (64×64 par exemple), il suffit de changer le profil du firmware ; le serveur et l'appli s'adaptent seuls.
4. **Aucune configuration réseau dans le code** :
   - le Wi-Fi se configure au premier démarrage par un **portail captif** (point d'accès `LEDPanel-XXXX`) puis reste en mémoire NVS. Cela remplace l'actuel `secrets.h` ;
   - le serveur est **découvert par mDNS** (`_ledpanel._tcp`) au lieu de l'IP en dur `192.168.1.97`. Une IP de secours peut être saisie dans le portail.

### 4.2 Architecture du firmware

```mermaid
flowchart TB
  subgraph CORE["lib/DeviceCore (commun aux deux objets)"]
    ID["Identity<br/>(ID depuis la MAC)"]
    PROV["Provisioning<br/>(portail captif, NVS)"]
    DISC["Discovery<br/>(mDNS + IP de secours)"]
    LINK["ServerLink<br/>(WebSocket, reconnexion, heartbeat)"]
    PROTO["Protocol<br/>(hello / ack / input / commandes)"]
  end
  subgraph DISPROLE["src/display"]
    DR["DisplayRole"]
    PROF["PanelProfile<br/>(géométrie, pins, clockHz, scanField…)"]
    DRV["lib/SUM2033<br/>(driver DMA existant)"]
  end
  subgraph REMROLE["src/remote"]
    RR["RemoteRole"]
    BTN["Buttons<br/>(anti-rebond 30 ms)"]
    POT["Potentiometer<br/>(moyenne + hystérésis)"]
  end
  DR --> LINK
  RR --> LINK
  DR --> PROF --> DRV
  RR --> BTN & POT
  LINK --> PROTO
  LINK --> DISC --> PROV
  PROTO --> ID
```

#### Tâches FreeRTOS

Chaque firmware est découpé en tâches FreeRTOS qui communiquent par files de messages. Le client WebSocket n'étant pas thread-safe, une seule tâche (`net`) y accède ; de même, une seule tâche pilote chaque actionneur.

**Panneau** (`src/main.cpp`, `src/display/DisplayRole`)

| Tâche | Cœur | Priorité | Type | Rôle |
|---|---|---|---|---|
| `net` | 0 | 3 | communication | WebSocket : reçoit frames et commandes, envoie les ACK |
| `display` | 1 | 2 | actionneur | Affiche les frames, applique la luminosité, écran d'attente |
| `boot_btn` | 1 | 1 | capteur | Bouton BOOT maintenu 5 s : réinitialise le Wi-Fi |

```mermaid
flowchart LR
  WS(("Serveur")) -->|frame binaire| NET["net (cœur 0)"]
  NET -->|tampon libre ← pool de 5| POOL[("Pool de tampons")]
  NET -->|file d'affichage<br/>frame / luminosité| DISP["display (cœur 1)"]
  DISP -->|rend le tampon| POOL
  DISP -->|file des ACK| NET
  NET -->|"{type:ack}"| WS
  DISP --> DALLE["Dalle LED (DMA)"]
  BTN["boot_btn"] -.->|reset Wi-Fi| NET
```

**Télécommande** (`src/remote/`)

| Tâche | Cœur | Priorité | Période | Type | Rôle |
|---|---|---|---|---|---|
| `net` | 0 | 3 | 2 ms | communication | WebSocket : envoie les messages `input` de la file d'événements |
| `buttons` | 1 | 2 | 5 ms | capteur | 6 boutons, anti-rebond 30 ms, appui long Fit = reset Wi-Fi |
| `pot` | 1 | 1 | 25 ms | capteur | Potentiomètre : moyenne sur 8 mesures, seuil 2 %, 10 messages/s max |
| `led` | 1 | 1 | — | actionneur | LED d'état : clignote sans serveur, fixe une fois connectée |

### 4.3 Modèle de données côté serveur

```mermaid
classDiagram
  class Device {
    +String id
    +DeviceKind kind
    +String name
    +String firmware
    +bool online
    +DateTime last_seen
  }
  class Display {
    +Capabilities caps
    +RenderOptions options
    +u8 hw_brightness
    +String current_media
    +usize gallery_index
    +bool paused
  }
  class Remote {
    +u8 button_count
    +bool has_potentiometer
    +String last_action
  }
  class Capabilities {
    +u16 width
    +u16 height
    +u8 chain_length
    +String driver
    +u32 max_fps
  }
  class RenderOptions {
    +FitMode fit_mode
    +ColorMode color_mode
    +Rgb background_color
    +f32 contrast
    +f32 gamma
    +i32 rotation_deg
    +bool flip_horizontal
    +bool flip_vertical
  }
  class Media {
    +String id
    +String name
    +String file
    +bool animated
    +u32 frame_count
    +DateTime created_at
    +VideoMeta? video
  }
  class DeviceSession {
    +Sender~Outgoing~ tx
    +u64 connection_id
    +Vec~Frame~ frames
    +usize next_frame
  }
  class AppState {
    +Display display
    +Remote remote
    +HashMap~String, DeviceSession~ sessions
    +Gallery gallery
    +Vec~Event~ journal
  }
  class Gallery {
    +Vec~Media~ items
    +save() media/index.json
  }
  Device <|-- Display
  Device <|-- Remote
  Display *-- Capabilities
  Display *-- RenderOptions
  Display --> Media : affiche
  Remote ..> Display : pilote
  AppState *-- Display
  AppState *-- Remote
  AppState o-- DeviceSession
  AppState *-- Gallery
  Gallery o-- Media
```

Les `RenderOptions` reprennent les options actuelles de `back/src/models.rs`. La taille de la matrice vient maintenant des `Capabilities` annoncées par le panneau, au lieu de `MatrixConfig` dans `config.json`.

**Luminosité** : le potentiomètre et le curseur de l'appli règlent la luminosité **matérielle** de la dalle (`setBrightness(0..63)` du driver). Le changement est instantané et ne demande pas de recalculer les frames. Les autres réglages (couleur, ajustement, miroirs, avancés) demandent une nouvelle conversion : le serveur reconvertit le média courant puis renvoie les frames.

### 4.4 Protocole WebSocket `/ws/device`

Les messages texte en JSON servent au contrôle. Les messages binaires transportent les frames : `width × height × 3` octets en RGB888, ligne par ligne, comme dans le format actuel.

| Sens | Message | Exemple |
|---|---|---|
| panneau → serveur | `hello` | `{"type":"hello","id":"panel-A1B2C3","kind":"display","fw":"1.2.0","caps":{"width":64,"height":32,"chain":2,"driver":"SUM2030","max_fps":290}}` |
| télécommande → serveur | `hello` | `{"type":"hello","id":"remote-7F3A21","kind":"remote","fw":"1.0.0","caps":{"buttons":6,"pot":true}}` |
| serveur → objet | `welcome` | `{"type":"welcome","brightness":40}` |
| serveur → panneau | *(binaire)* | frame RGB888 |
| panneau → serveur | `ack` | `{"type":"ack"}` : frame affichée. Contrôle de flux : au plus 4 frames non confirmées (pool de 5 tampons côté panneau) |
| serveur → panneau | `brightness` | `{"type":"brightness","value":40}` (0–63) |
| télécommande → serveur | `input` | `{"type":"input","action":"next"}` |
| télécommande → serveur | `input` (potentiomètre) | `{"type":"input","action":"brightness","value":0.62}` |

Actions de la télécommande : `prev`, `next`, `brightness`, `cycle_color_mode`, `toggle_flip_h`, `toggle_flip_v`, `cycle_fit_mode`.

### 4.5 API REST (`/api`)

| Méthode | Route | Rôle |
|---|---|---|
| `GET` | `/api/auth/status` | Public : `{"has_users": bool}` (faut-il créer le premier compte ?) |
| `POST` | `/api/auth/setup` | Public, tant qu'aucun compte n'existe : crée le premier compte et ouvre la session |
| `POST` | `/api/auth/login` | Public : `{"username","password"}` → cookie de session + `{"token","user"}` |
| `POST` | `/api/auth/logout` | Ferme la session |
| `GET` | `/api/auth/me` | Utilisateur connecté |
| `GET` / `POST` | `/api/users` | Liste / création d'un compte (par un utilisateur connecté) |
| `DELETE` | `/api/users/{username}` | Supprime un compte (pas le sien) et ferme ses sessions |
| `GET` | `/api/devices` | État du panneau et de la télécommande |
| `GET` / `PUT` | `/api/display/options` | Lire / modifier les `RenderOptions` |
| `PUT` | `/api/display/brightness` | `{"value":0.62}` |
| `POST` | `/api/display/play` | `{"media_id":"…"}` : afficher un média |
| `POST` | `/api/display/command` | Mêmes actions que la télécommande (`next`, `prev`, `pause`…) |
| `POST` | `/api/display/seek` | `{"position_ms": …}` : position dans l'animation affichée (barre de progression) ; une pause reste une pause |
| `GET` / `POST` | `/api/media` | Liste / import (multipart) |
| `DELETE` | `/api/media/{id}` | Supprimer |
| `GET` | `/api/media/{id}/thumbnail` | Vignette |
| `GET` | `/api/media/{id}/preview` | Rendu converti pour le panneau (PNG / GIF / MP4) |
| `GET` | `/api/media/{id}/audio` | Bande son d'une vidéo (AAC, requêtes `Range` acceptées) ; `404` si la vidéo n'a pas de son |
| `GET` | `/api/media/{id}/bitcrush_audio` | Bande son dégradée (WAV) : `?bits=4..64&downsample=1..32` (WAV 16 bits jusqu'à 16 bits, flottant 32 bits au-delà ; aucune perte au-delà de 24 bits), même durée et mêmes canaux ; `Range` accepté ; `404` sans son |
| `WS` | `/ws/app` | Événements poussés à l'appli : `device_online`, `device_offline`, `display_state`, `journal` |

Toutes les routes, sauf `/api/auth/status`, `/setup`, `/login`, `/logout` et `/ws/device`, exigent une session : cookie `led_session` (`HttpOnly`, posé à la connexion, envoyé aussi par les images et `/ws/app`) ou en-tête `Authorization: Bearer <token>`. Sans session : `401`. Mots de passe hachés avec Argon2 dans `data/users.json`. Les objets (`/ws/device`) ne sont pas authentifiés : la sécurisation des échanges n'est pas exigée par le sujet. Chaque entrée du journal faite depuis l'appli porte le nom de l'utilisateur (`user`).

## 5. Maquette de l'application web

### Tableau de bord

![Maquette : tableau de bord](maquettes/app-web-tableau-de-bord.svg)

- **Panneau LED** : aperçu de la matrice 64×32 avec ce qui est affiché, média en cours, boutons Précédente / Suivante, position dans la galerie, Pause.
- **Réglages d'affichage** : luminosité (synchronisée avec le potentiomètre), mode couleur et ajustement (chaque réglage indique le bouton correspondant de la télécommande), miroirs, puis une section « Avancé » : contraste, gamma, rotation, couleur de fond.
- **Galerie** : médias stockés sur le serveur, le média à l'écran mis en évidence, import par clic ou glisser-déposer. Un clic sur une vignette l'affiche sur le panneau.

### Objets

![Maquette : objets connectés](maquettes/app-web-objets.svg)

- **Fiche du panneau** : identifiant, IP, firmware, matrice, driver, Wi-Fi, durée de connexion. Actions : Identifier, Renommer, Redémarrer.
- **Fiche de la télécommande** : identifiant, IP, firmware, schéma des commandes avec la dernière touche pressée en surbrillance, mode « Tester les boutons ».
- **Journal d'activité** en temps réel : qui a fait quoi (télécommande, app web, connexions).

L'en-tête affiche en permanence l'état du panneau et de la télécommande. Un onglet **Galerie** dédié, non maquetté ici, donne la vue complète de la galerie : tri, suppression, renommage.

Stack prévue pour le nouveau front : Vue 3 + Vite + TypeScript, `vue-router` pour les 3 onglets, `pinia` (un store alimenté par `/ws/app`). Le front est compilé puis servi par le back. La mise en page est responsive et s'utilise aussi depuis un téléphone.

## 6. Scénarios d'usage

### Scénario 1 — Mise en service et premier GIF

*Alex branche le panneau pour la première fois et veut y afficher un GIF depuis son ordinateur.*

```mermaid
sequenceDiagram
  actor U as Utilisateur
  participant D as Panneau LED
  participant S as Serveur
  participant A as App web

  U->>D: Branche l'alimentation
  D->>D: Pas de Wi-Fi en NVS → point d'accès "LEDPanel-B2C3"
  U->>D: Se connecte au portail, saisit le Wi-Fi
  D->>D: Redémarre, rejoint le Wi-Fi
  D->>S: Découverte mDNS puis WS /ws/device
  D->>S: hello {id, kind:display, caps:64×32}
  S-->>A: device_online (panneau)
  U->>A: Importe halteroman.gif (glisser-déposer)
  A->>S: POST /api/media
  U->>A: Clique sur la vignette
  A->>S: POST /api/display/play
  S->>S: Décode + convertit en 64×32
  loop Animation
    S->>D: frame binaire RGB888
    D->>S: ack
  end
  S-->>A: display_state (halteroman.gif à l'écran)
```

### Scénario 2 — Contrôle à la télécommande

*Sans ordinateur, Alex fait défiler les images, baisse la luminosité le soir et passe en niveaux de gris. L'appli, ouverte sur un autre poste, suit en direct.*

```mermaid
sequenceDiagram
  actor U as Utilisateur
  participant R as Télécommande
  participant S as Serveur
  participant D as Panneau LED
  participant A as App web (ouverte)

  U->>R: Appui ▶
  R->>S: input {action:"next"}
  S->>S: gallery_index + 1, conversion du média
  S->>D: nouvelles frames
  S-->>A: display_state (média 4/12)
  U->>R: Tourne le potentiomètre
  R->>S: input {action:"brightness", value:0.30}
  S->>D: brightness {value:19}
  S-->>A: display_state (luminosité 30 %)
  U->>R: Appui Couleur (×2)
  R->>S: input {action:"cycle_color_mode"} ×2
  S->>S: RGB888 → RGB565 → GRAYSCALE, conversion
  S->>D: nouvelles frames
  S-->>A: display_state (niveaux de gris)
```

### Scénario 3 — Coupure et reprise

*Le panneau est débranché pour être déplacé, puis rebranché.*

1. Le serveur ne reçoit plus de réponse aux pings. Après 20 s au plus, il ferme la session et l'appli affiche « Panneau hors ligne ». Les boutons de contrôle de l'appli sont grisés.
2. Pendant la coupure, Alex appuie sur ▶ à la télécommande. Le serveur avance quand même dans la galerie, l'appli le montre, et le journal indique « panneau hors ligne ».
3. Au rebranchement, le panneau rejoint le Wi-Fi (identifiants en NVS) et retrouve le serveur par mDNS. Il renvoie `hello`.
4. Le serveur reconnaît `panel-A1B2C3` et lui renvoie la luminosité et le média courant avec ses réglages. Le panneau reprend exactement où il en était, sans intervention.

## 8. Écarts avec l'existant et étapes de réalisation

| Existant | Cible |
|---|---|
| Une seule connexion WebSocket, sans savoir qui est connecté | Une session par objet (panneau, télécommande), identifiée par le `hello` |
| Taille de matrice dans `config.json` | Taille annoncée par le panneau (`caps`) |
| Wi-Fi dans `secrets.h`, IP du serveur en dur | Portail captif + NVS, découverte mDNS |
| Médias non stockés côté serveur | Galerie `data/media/` + `index.json` |
| Routes `/`, `/config`, `/esp`, `/esp/ws` | API `/api/...`, `/ws/device`, `/ws/app`, front servi par le back |
| — | Firmware de la télécommande |
| Front actuel | Nouveau front d'après la maquette |

Ordre de réalisation proposé :
1. Back : message `hello`, sessions par objet, état du panneau persistant.
2. Back : galerie persistante et commandes `next` / `prev` / `play` / `pause`.
3. Firmware de la télécommande : boutons et potentiomètre, messages `input`.
4. Nouveau front Vue d'après la maquette, connecté à `/ws/app`.
5. Firmware : portail captif + mDNS, profils PlatformIO.
6. Tests de bout en bout. L'émulateur `emulator.py` permet de travailler sans le panneau ; il doit lui aussi envoyer `hello`.

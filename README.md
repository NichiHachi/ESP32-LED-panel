# ESP32 LED Panel

Un panneau LED RGB de **64 × 32 pixels**, piloté par un ESP32, qui affiche des **images, des GIF animés et des vidéos**. On le contrôle depuis une **application web** (sur PC ou téléphone) ou depuis une **télécommande** à boutons.

## Fonctionnalités

- **Galerie de médias.**
  - Formats : PNG, JPEG, GIF, WebP, ZIP d'images et vidéos (MP4, MOV, MKV…), jusqu'à 400 Mo par fichier.
  - Import par glisser-déposer.
- **Lecture.**
  - Précédent / suivant, pause.
  - Barre de progression pour se déplacer dans un GIF ou une vidéo.
- **Aperçu en direct.** L'application montre exactement ce qu'affiche le panneau, au même instant.
- **Son des vidéos.** Il est joué par le navigateur, calé sur le panneau, avec réglage du volume et un effet *bitcrush*.
- **Réglages d'affichage.**
  - Luminosité.
  - Mode couleur : RGB888, RGB565 ou niveaux de gris.
  - Ajustement de l'image : bandes noires, recadrage ou étirement.
  - Miroirs, rotation, contraste, gamma, couleur de fond.
- **Télécommande.** 6 boutons et un potentiomètre de luminosité. Chaque action apparaît aussitôt dans l'application.
- **Comptes utilisateurs.** Plusieurs utilisateurs, avec écran de connexion.
- **Supervision.** État des objets (en ligne ou hors ligne) et journal d'activité indiquant qui a fait quoi.

## Comment ça marche

```
 Navigateur (PC / téléphone)
        │  HTTP + WebSocket
        ▼
 Serveur (PC local, Rust)  ── stocke la galerie, convertit les images
        │  WebSocket (Wi-Fi)
        ├──► Panneau LED (ESP32-S3 + 2 dalles 32×32)
        └──◄ Télécommande (ESP32, simulée dans Wokwi)
```

Le serveur convertit chaque média à la taille du panneau et lui envoie des images prêtes à afficher. Le panneau se contente de les afficher.

## Structure du dépôt

| Dossier | Contenu |
|---|---|
| [`back/`](back/) | Serveur Rust (Axum) : API REST, WebSockets, conversion des médias. Il sert aussi l'application web |
| [`front/`](front/) | Application web (Vue 3 + TypeScript + Vite) |
| [`SUM2030GAS2-ESP32-PWM-LED-MATRIX/`](SUM2030GAS2-ESP32-PWM-LED-MATRIX/) | Firmwares PlatformIO : panneau et télécommande. C'est une librairie par xmake que nous avons modifié pour l'adapter à notre puce pilote |
| [`docs/`](docs/) | Conception, maquettes, diagrammes, rapport |
| `emulator.py` | Émulateur du panneau sur PC (pygame), pour travailler sans le matériel |

---

## Démarrage rapide

### Prérequis

| Outil | Pour quoi | Installation (Windows) |
|---|---|---|
| [Rust](https://rustup.rs) | Le serveur | `winget install Rustlang.Rustup` |
| [Node.js](https://nodejs.org) 20+ | L'application web | `winget install OpenJS.NodeJS.LTS` |
| ffmpeg | Importer des vidéos | `winget install Gyan.FFmpeg` |
| [PlatformIO](https://platformio.org) | Flasher l'ESP32 | Extension VS Code « PlatformIO IDE » |

Docker peut remplacer Rust, Node et ffmpeg (voir plus bas).

### 1. Compiler l'application web

```bash
cd front
npm install
npm run build
```

### 2. Lancer le serveur

```bash
cd back
cargo run --release
```

L'application est sur **http://localhost:18080**. Depuis un téléphone sur le même Wi-Fi : `http://<ip-du-pc>:18080`. Pour connaître l'IP du PC, lance `ipconfig` et lis la ligne « Adresse IPv4 ».

Le pare-feu du PC doit autoriser `esp-led-manager` sur le port **18080**.

### 3. Créer le premier compte

À la première ouverture, l'application demande de créer un compte. D'autres comptes peuvent ensuite être ajoutés dans l'onglet **Utilisateurs**.

### Avec Docker (alternative)

```bash
docker compose up -d --build
```

L'application est alors sur **http://localhost:5173**. Les données restent dans `back/data/`, partagées avec `cargo run` : ne lance pas les deux en même temps.

ATTENTION !! Le docker n'est pas encore opérationnel et bloque actuellement le réseau 

---

## Connecter le panneau LED

### Flasher le firmware

Branche l'ESP32-S3 par son port USB **« UART »**, puis :

```bash
cd SUM2030GAS2-ESP32-PWM-LED-MATRIX
pio run -e esp32-s3-zero -t upload
```

PlatformIO trouve le port tout seul. Sinon, ajoute `--upload-port COM7`.

### Le connecter au Wi-Fi

1. Au premier démarrage, le panneau crée un réseau Wi-Fi **`LEDPanel-XXXX`**, sans mot de passe.
2. Connecte-toi à ce réseau avec ton téléphone. La page de configuration s'ouvre toute seule ; sinon, va sur **http://192.168.4.1**.
3. Clique sur **Configure WiFi**, choisis ton réseau et saisis son mot de passe.
4. Dans **« IP de secours du serveur »**, mets l'IP du PC qui fait tourner le serveur.
5. Clique sur **Save**. Le panneau redémarre, rejoint ton Wi-Fi puis trouve le serveur.

Le panneau apparaît alors **en ligne** dans l'onglet **Objets**.

À savoir :
- L'ESP32 ne fonctionne qu'en **Wi-Fi 2,4 GHz**.
- Le panneau cherche d'abord le serveur automatiquement (mDNS). Si ça ne marche pas, par exemple sur un partage de connexion de téléphone ou avec Docker, il utilise l'IP de secours.
- **Pour changer de réseau :** maintiens le bouton **BOOT** 5 secondes, puis relâche-le. Le panneau oublie son Wi-Fi et rouvre `LEDPanel-XXXX`.

### Voir les logs du panneau

```bash
pio device monitor -b 115200
```

---

## La télécommande (simulation Wokwi)

La télécommande est simulée avec l'extension VS Code **Wokwi Simulator**. Le firmware qui tourne dans la simulation est le vrai firmware, et il se connecte au serveur comme une vraie carte.

1. Installe l'extension **Wokwi Simulator**, puis F1 > « Wokwi: Request a New License ».
2. Ouvre le dossier `SUM2030GAS2-ESP32-PWM-LED-MATRIX` dans VS Code.
3. Lance le serveur, puis compile la télécommande :
   ```bash
   pio run -e remote-wokwi
   ```
4. F1 > « Wokwi: Start Simulator ».

| Touche (après un clic dans le schéma) | Action |
|---|---|
| ← / → | Image précédente / suivante |
| C | Mode couleur |
| F | Ajustement de l'image |
| H / V | Miroir horizontal / vertical |
| Potentiomètre (clic puis ← / →) | Luminosité |

La LED verte clignote tant que le serveur n'est pas joint, puis reste allumée.

---

## Utiliser l'application

| Onglet | Ce qu'on y fait |
|---|---|
| **Tableau de bord** | Aperçu du panneau, média en cours, ◀ ▶ ⏸, barre de progression, son, réglages d'affichage, galerie rapide |
| **Galerie** | Tous les médias : import, tri, suppression. Un clic sur une vignette l'affiche sur le panneau |
| **Objets** | État du panneau et de la télécommande, dernière touche pressée, journal d'activité |
| **Utilisateurs** | Créer ou supprimer des comptes |

---

## Sans matériel : l'émulateur

```bash
pip install pygame websockets
python emulator.py
```

Une fenêtre affiche ce que montrerait le panneau.

## Tests

```bash
cd back && cargo test           # tests unitaires + intégration (faux panneau et télécommande)
cd front && npm run test:e2e    # Playwright : écrans, mise en page, synchronisation (bureau et mobile)
```

## Dépannage

| Problème | Solution |
|---|---|
| Le panneau reste « hors ligne » | Vérifie que le serveur tourne et que le pare-feu autorise le port 18080. Regarde les logs série : une ligne `WS : échec de connexion` indique une mauvaise IP de secours, à corriger par BOOT 5 s puis le portail |
| Le réseau `LEDPanel-XXXX` n'apparaît pas | Le panneau est sans doute déjà connecté à un Wi-Fi enregistré. Maintiens BOOT 5 s puis relâche-le |
| L'import d'une vidéo échoue | Installe ffmpeg, vérifie qu'il est dans le PATH, puis relance le serveur |
| Une vidéo n'a pas de son | Elle a été importée avant l'ajout du son : réimporte-la |
| `cargo run` échoue (fichier verrouillé) | Un serveur tourne déjà : arrête-le d'abord |

## Pour aller plus loin

- [docs/conception.md](docs/conception.md) : conception détaillée, protocole, API complète.
- [docs/rapport.md](docs/rapport.md) : rapport du projet.
- [back/README.md](back/README.md) : serveur, variables d'environnement, routes.
- [front/README.md](front/README.md) : application web et tests.

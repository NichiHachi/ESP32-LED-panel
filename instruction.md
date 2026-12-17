# Lancer le projet

## 1. Appli web (à recompiler après chaque changement du front)
```powershell
cd front
npm install
npm run build
```

## 2. Serveur (sert l'API, le WebSocket des objets et l'appli web)
Prérequis pour importer des vidéos MP4 : **ffmpeg** dans le PATH
(`winget install Gyan.FFmpeg`).

```powershell
cd back
cargo run --release
```
L'appli s'ouvre sur `http://<ip-du-pc>:18080` (PC ou téléphone sur le même Wi-Fi).
Les données (galerie, état du panneau) sont dans `back/data/`.

Variables utiles : `RUST_LOG=debug` (logs détaillés), `LED_ADVERTISE_IP=192.168.1.113`
(force l'adresse annoncée en mDNS), `LED_DATA_DIR`, `LED_FRONT_DIR`.

Pour développer le front avec rechargement à chaud : `cd front && npm run dev`
(http://localhost:5173, l'API est relayée vers le port 18080).

## 3. Panneau (ESP32-S3)
Flasher (port « UART » de la carte, COM7 ici) :
```powershell
cd SUM2033GAS2-ESP32-PWM-LED-MATRIX
~\.platformio\penv\Scripts\pio.exe run -t upload --upload-port COM7
```
Logs série :
```powershell
~\.platformio\penv\Scripts\pio.exe device monitor -b 115200 -p COM7
```

Au démarrage, le panneau :
1. se connecte au Wi-Fi enregistré. Sans Wi-Fi connu, il ouvre le réseau
   **LEDPanel-XXXX** : s'y connecter avec un téléphone et saisir le Wi-Fi
   (et éventuellement l'IP de secours du serveur) ;
2. cherche le serveur en mDNS (`_ledpanel._tcp`), sinon utilise l'IP de secours
   (`192.168.1.113` par défaut, modifiable dans le portail ou dans `platformio.ini`) ;
3. se connecte à `/ws/device` et s'annonce avec un `hello`.

Bouton **BOOT maintenu 5 s** : oublie le Wi-Fi et rouvre le portail.

## 4. Sans panneau : émulateur
```powershell
pip install pygame websockets
python emulator.py
```

## Envoyer une image en ligne de commande
```powershell
curl.exe -F "image=@back/example/halteroman.gif" http://192.168.1.113:18080/api/media
curl.exe -X POST -H "Content-Type: application/json" -d "{\"media_id\":\"<id>\"}" http://192.168.1.113:18080/api/display/play
```

## 5. Télécommande simulée (Wokwi for VS Code)
La version navigateur gratuite de Wokwi ne peut pas joindre le PC. L'extension
VS Code, elle, intègre la passerelle privée : l'ESP32 simulé joint le serveur
via `host.wokwi.internal`.

1. Installer l'extension **Wokwi Simulator** (`wokwi.wokwi-vscode`), puis
   F1 > « Wokwi: Request a New License » (compte Wokwi).
2. Ouvrir le dossier `SUM2033GAS2-ESP32-PWM-LED-MATRIX` dans VS Code (Fichier >
   Ouvrir le dossier) : Wokwi y trouve `wokwi.toml` et `diagram.json`.
3. Lancer le serveur (`cd back && cargo run --release`).
4. Compiler le firmware simulé :
   ```powershell
   ~\.platformio\penv\Scripts\pio.exe run -e remote-wokwi
   ```
5. F1 > « Wokwi: Start Simulator ». La télécommande se connecte, apparaît en
   ligne dans l'appli (onglet Objets) et pilote le panneau.

Commandes (cliquer d'abord dans le schéma) : ← / → précédente / suivante,
C couleur, F ajustement, H / V miroirs. Potentiomètre : cliquer dessus puis
← / → (fin), PgPréc / PgSuiv (grossier). La LED verte clignote tant que le
serveur n'est pas joint, puis reste allumée.

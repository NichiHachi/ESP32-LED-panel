// Firmware du panneau LED (docs/conception.md §4.2) : socle DeviceCore + rôle
// d'afficheur, découpé en tâches FreeRTOS.
//
// Démarrage (setup) : dalle → Wi-Fi (portail captif "LEDPanel-XXXX" si besoin)
// → découverte du serveur (mDNS, sinon IP de secours). Puis trois tâches :
//
//   tâche      cœur  priorité  rôle
//   net         0      3       WebSocket /ws/device : réception des frames et
//                              commandes, envoi des ACK (seule à toucher au client)
//   display     1      2       actionneur : affichage des frames, luminosité,
//                              écran d'attente (seule à piloter la dalle)
//   boot_btn    1      1       capteur : bouton BOOT maintenu 5 s → oublie le
//                              Wi-Fi et rouvre le portail
//
// Communication : files FreeRTOS (frames, commandes, ACK) et pool de tampons
// (voir DisplayRole).

#include <Arduino.h>
#include <DeviceCore.h>

#include "display/DisplayRole.h"
#include "display/PanelProfile.h"

#ifndef LEDPANEL_FIRMWARE_VERSION
#define LEDPANEL_FIRMWARE_VERSION "2.0.0"
#endif
// IP de secours proposée dans le portail (modifiable sans reflasher).
#ifndef LEDPANEL_DEFAULT_SERVER
#define LEDPANEL_DEFAULT_SERVER ""
#endif

static const uint8_t kBootButton = 0;
static const uint32_t kResetHoldMs = 5000;

static DisplayRole display(sum2030TwoByThirtyTwo());
static devicecore::Provisioning provisioning;
static devicecore::Discovery discovery;
static devicecore::ServerLink serverLink;
static String deviceId;

// Tâche réseau : WebSocket, ACK de la tâche d'affichage, état de connexion.
static void netTask(void*) {
  while (true) {
    serverLink.loop();
    display.flushAcks();
    display.setConnected(serverLink.connected());
    vTaskDelay(pdMS_TO_TICKS(1));
  }
}

// Tâche capteur : bouton BOOT (scruté toutes les 50 ms).
static void bootButtonTask(void*) {
  TickType_t pressedSince = 0;
  while (true) {
    if (digitalRead(kBootButton) == LOW) {
      if (pressedSince == 0) pressedSince = xTaskGetTickCount();
      if (xTaskGetTickCount() - pressedSince > pdMS_TO_TICKS(kResetHoldMs)) {
        Serial.println("Bouton BOOT maintenu : réinitialisation du Wi-Fi");
        provisioning.reset();  // redémarre la carte
      }
    } else {
      pressedSince = 0;
    }
    vTaskDelay(pdMS_TO_TICKS(50));
  }
}

void setup() {
  Serial.begin(115200);
  delay(200);
  pinMode(kBootButton, INPUT_PULLUP);

  deviceId = devicecore::deviceId("panel");
  Serial.printf("\n%s — firmware %s\n", deviceId.c_str(), LEDPANEL_FIRMWARE_VERSION);

  display.begin();
  provisioning.begin(LEDPANEL_DEFAULT_SERVER);
  discovery.begin(deviceId, provisioning.fallbackServer());
  display.attach(serverLink, discovery, deviceId, LEDPANEL_FIRMWARE_VERSION);

  display.startTask(2, 1);
  xTaskCreatePinnedToCore(netTask, "net", 8192, nullptr, 3, nullptr, 0);
  xTaskCreatePinnedToCore(bootButtonTask, "boot_btn", 2048, nullptr, 1, nullptr, 1);
  Serial.println("Tâches FreeRTOS démarrées : net (cœur 0), display et boot_btn (cœur 1)");
}

// Tout se passe dans les tâches : la tâche Arduino "loop" n'a plus d'utilité.
void loop() {
  vTaskDelete(nullptr);
}

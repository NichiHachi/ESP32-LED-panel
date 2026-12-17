// Firmware de la télécommande (docs/conception.md §4.2) : socle DeviceCore +
// rôle télécommande, découpé en tâches FreeRTOS. Simulé dans Wokwi (env
// PlatformIO "remote-wokwi" : Wi-Fi Wokwi-GUEST, serveur host.wokwi.internal).
//
//   tâche     cœur  priorité  rôle
//   net        0      3       WebSocket /ws/device, envoi des messages "input"
//   buttons    1      2       capteur : 6 boutons, anti-rebond (5 ms)
//   pot        1      1       capteur : potentiomètre de luminosité (25 ms)
//   led        1      1       actionneur : LED d'état
//
// Les tâches capteurs déposent leurs événements dans une file que la tâche
// réseau vide (voir RemoteRole).

#include <Arduino.h>
#include <DeviceCore.h>

#include "RemoteRole.h"

#ifndef LEDPANEL_FIRMWARE_VERSION
#define LEDPANEL_FIRMWARE_VERSION "1.0.0"
#endif
#ifndef LEDPANEL_DEFAULT_SERVER
#define LEDPANEL_DEFAULT_SERVER ""
#endif

static RemoteRole remote;
static devicecore::Provisioning provisioning;
static devicecore::Discovery discovery;
static devicecore::ServerLink serverLink;

static void netTask(void*) {
  while (true) {
    serverLink.loop();
    remote.setConnected(serverLink.connected());
    if (remote.flushEvents()) {
      Serial.println("Bouton Fit maintenu 3 s : réinitialisation du Wi-Fi");
      provisioning.reset();
    }
    vTaskDelay(pdMS_TO_TICKS(2));
  }
}

void setup() {
  Serial.begin(115200);
  delay(200);
  const String id = devicecore::deviceId("remote");
  Serial.printf("\n%s — firmware %s\n", id.c_str(), LEDPANEL_FIRMWARE_VERSION);

  remote.begin();
  remote.startTasks();  // la LED clignote déjà pendant la connexion Wi-Fi
  provisioning.begin(LEDPANEL_DEFAULT_SERVER);
  discovery.begin(id, provisioning.fallbackServer());
  remote.attach(serverLink, discovery, id, LEDPANEL_FIRMWARE_VERSION);
  xTaskCreatePinnedToCore(netTask, "net", 8192, nullptr, 3, nullptr, 0);
  Serial.println("Tâches FreeRTOS démarrées : net (cœur 0), buttons, pot et led (cœur 1)");
}

void loop() {
  vTaskDelete(nullptr);
}

#pragma once
// RemoteRole (docs/conception.md §4.2) : 6 boutons + 1 potentiomètre.
//
// Découpage FreeRTOS :
//   - tâche "buttons" (capteur, toutes les 5 ms) : anti-rebond, un événement
//     par appui ; appui long sur Fit = demande de réinitialisation Wi-Fi ;
//   - tâche "pot" (capteur, toutes les 25 ms) : moyenne, seuil de 2 %,
//     10 événements/s au plus ;
//   - tâche "led" (actionneur) : LED d'état (clignote = pas de serveur, fixe =
//     connecté) ;
//   - la tâche réseau (main_remote.cpp) vide la file d'événements et envoie
//     les messages "input" (§4.4) : seule à toucher au client WebSocket.

#include <DeviceCore.h>
#include <atomic>

struct RemotePins {
  uint8_t prev = 25;
  uint8_t next = 26;
  uint8_t color = 27;
  uint8_t flipH = 14;
  uint8_t flipV = 13;
  uint8_t fit = 16;
  uint8_t pot = 34;  // ADC1 : l'ADC2 est inutilisable quand le Wi-Fi est actif
  uint8_t led = 2;
};

class RemoteRole {
 public:
  explicit RemoteRole(const RemotePins& pins = RemotePins());

  void begin();
  void attach(devicecore::ServerLink& link, devicecore::Discovery& discovery, const String& id,
              const char* firmware);

  // Démarre les tâches capteurs et actionneur.
  void startTasks();

  // À appeler par la tâche réseau : envoie les événements en attente.
  // Renvoie true si une réinitialisation Wi-Fi est demandée.
  bool flushEvents();

  void setConnected(bool connected) { connected_.store(connected); }

 private:
  struct Event {
    const char* action;  // nullptr = demande de réinitialisation Wi-Fi
    float value;
    bool hasValue;
  };

  struct Button {
    uint8_t pin;
    const char* action;
    bool stable;  // true = relâché (pull-up)
    bool lastRead;
    TickType_t changedAt;
    TickType_t pressedAt;
  };

  static void buttonsTask(void* self);
  static void potTask(void* self);
  static void ledTask(void* self);
  void pollButtons();
  void pollPot();
  float readPot();
  void push(const Event& event);

  RemotePins pins_;
  Button buttons_[6];
  devicecore::ServerLink* link_ = nullptr;
  QueueHandle_t events_ = nullptr;

  std::atomic<bool> connected_{false};
  std::atomic<bool> rebaselinePot_{true};  // positionné à chaque "welcome"
  float lastSentPot_ = -1.0f;
  TickType_t lastPotSend_ = 0;
};

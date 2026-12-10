#pragma once
// DisplayRole (docs/conception.md §4.2) : affichage des frames RGB888 reçues.
//
// Découpage FreeRTOS :
//   - tâche "net" (main.cpp, cœur 0) : WebSocket. Le callback de réception copie
//     chaque frame dans un tampon libre et le place dans la file d'affichage ;
//     elle envoie aussi les ACK produits par la tâche d'affichage.
//   - tâche "display" (cœur 1, actionneur) : seule à piloter la dalle. Elle
//     affiche les frames, applique la luminosité et l'écran d'attente.
// Le client WebSocket n'étant pas thread-safe, seule la tâche "net" y touche.

#include <DeviceCore.h>
#include <Sum2033Display.h>
#include <atomic>

#include "PanelProfile.h"

class DisplayRole {
 public:
  explicit DisplayRole(const PanelProfile& profile);

  // Initialise la dalle, les files et le pool de tampons. Bloque (message série
  // en boucle) en cas d'échec.
  void begin();

  // Branche le rôle sur le lien serveur (hello, frames, messages). Les
  // callbacks s'exécutent dans la tâche qui appelle ServerLink::loop().
  void attach(devicecore::ServerLink& link, devicecore::Discovery& discovery, const String& id,
              const char* firmware);

  // Démarre la tâche d'affichage.
  void startTask(UBaseType_t priority, BaseType_t core);

  // À appeler par la tâche réseau : envoie les ACK en attente.
  void flushAcks();

  // État de la connexion, mis à jour par la tâche réseau (écran d'attente).
  void setConnected(bool connected) { connected_.store(connected); }

 private:
  enum class Kind : uint8_t { Frame, Brightness };
  struct Message {
    Kind kind;
    uint8_t* buffer;  // Frame : tampon du pool, rendu après affichage
    int value;        // Brightness : 0..63
  };

  // Fenêtre du serveur (4 frames non confirmées, back/src/device_ws.rs) + 1 en
  // cours d'affichage : 5 × 6 Ko = 30 Ko de RAM interne.
  static constexpr size_t kPoolSize = 5;
  static constexpr uint32_t kIdleBlinkMs = 500;

  static void taskEntry(void* self);
  void run();
  void show(uint8_t* buffer);
  void applyBrightness(int value);
  void idleBlink();

  PanelProfile profile_;
  Sum2033Display display_;
  devicecore::ServerLink* link_ = nullptr;
  size_t frameBytes_ = 0;

  QueueHandle_t displayQueue_ = nullptr;  // Message : réseau → affichage
  QueueHandle_t freeBuffers_ = nullptr;   // uint8_t* : tampons disponibles
  QueueHandle_t acks_ = nullptr;          // uint8_t : affichage → réseau (1 par frame)
  uint8_t* pool_[kPoolSize] = {};

  std::atomic<bool> connected_{false};
  bool hasFrame_ = false;
  bool blinkOn_ = false;
};

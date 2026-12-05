#pragma once
// ServerLink (docs/conception.md §4.2) : WebSocket vers /ws/device, envoi du
// hello à chaque connexion, reconnexion automatique avec redécouverte.

#include <Arduino.h>
#include <ArduinoWebsockets.h>
#include <functional>

#include "Discovery.h"
#include "Protocol.h"

namespace devicecore {

class ServerLink {
 public:
  using HelloBuilder = std::function<String()>;
  using TextHandler = std::function<void(const protocol::Incoming&)>;
  using BinaryHandler = std::function<void(const uint8_t* data, size_t length)>;

  void begin(Discovery& discovery, HelloBuilder hello);
  void onText(TextHandler handler) { onText_ = handler; }
  void onBinary(BinaryHandler handler) { onBinary_ = handler; }

  // À appeler dans loop() : réception, ou tentative de (re)connexion.
  void loop();

  bool connected() { return client_.available(); }
  bool send(const String& text);

 private:
  bool connect();

  websockets::WebsocketsClient client_;
  Discovery* discovery_ = nullptr;
  HelloBuilder hello_;
  TextHandler onText_;
  BinaryHandler onBinary_;
  uint32_t lastAttempt_ = 0;
  bool everTried_ = false;
};

}  // namespace devicecore

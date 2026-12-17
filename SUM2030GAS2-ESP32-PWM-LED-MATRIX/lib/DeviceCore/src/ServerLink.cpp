#include "ServerLink.h"

#include <WiFi.h>

namespace devicecore {

using namespace websockets;

static const uint32_t kRetryMs = 5000;
static const char* kPath = "/ws/device";

void ServerLink::begin(Discovery& discovery, HelloBuilder hello) {
  discovery_ = &discovery;
  hello_ = hello;

  client_.onMessage([this](WebsocketsMessage message) {
    if (message.isBinary()) {
      if (onBinary_) onBinary_(reinterpret_cast<const uint8_t*>(message.c_str()), message.length());
      return;
    }
    protocol::Incoming incoming;
    if (protocol::parse(message.data(), incoming)) {
      if (onText_) onText_(incoming);
    } else {
      Serial.printf("WS : message illisible : %s\n", message.data().c_str());
    }
  });

  client_.onEvent([](WebsocketsEvent event, String) {
    if (event == WebsocketsEvent::ConnectionOpened) Serial.println("WS connecté");
    if (event == WebsocketsEvent::ConnectionClosed) Serial.println("WS fermé");
  });
}

bool ServerLink::connect() {
  ServerAddress server;
  if (!discovery_ || !discovery_->find(server)) {
    Serial.println("WS : aucun serveur trouvé (mDNS) et pas d'IP de secours");
    return false;
  }
  Serial.printf("WS : connexion à ws://%s:%u%s (%s)\n", server.host.c_str(), server.port, kPath,
                server.viaMdns ? "mDNS" : "IP de secours");
  if (!client_.connect(server.host, server.port, kPath)) {
    Serial.println("WS : échec de connexion");
    return false;
  }
  return client_.send(hello_());
}

void ServerLink::loop() {
  if (WiFi.status() != WL_CONNECTED) return;
  if (client_.available()) {
    client_.poll();
    return;
  }
  if (everTried_ && millis() - lastAttempt_ < kRetryMs) return;
  everTried_ = true;
  lastAttempt_ = millis();
  connect();
}

bool ServerLink::send(const String& text) {
  return client_.available() && client_.send(text);
}

}  // namespace devicecore

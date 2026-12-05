#pragma once
// Découverte du serveur (docs/conception.md §4.1) : recherche mDNS du service
// "_ledpanel._tcp", puis IP de secours saisie dans le portail.

#include <Arduino.h>

namespace devicecore {

struct ServerAddress {
  String host;
  uint16_t port = 18080;
  bool viaMdns = false;
};

class Discovery {
 public:
  // hostname : nom mDNS de l'objet (son identifiant).
  void begin(const String& hostname, const String& fallbackHost, uint16_t fallbackPort = 18080);

  // Interroge le réseau (environ 1 s). Renvoie false si aucune adresse n'est connue.
  bool find(ServerAddress& out);

 private:
  bool started_ = false;
  String fallbackHost_;
  uint16_t fallbackPort_ = 18080;
};

}  // namespace devicecore

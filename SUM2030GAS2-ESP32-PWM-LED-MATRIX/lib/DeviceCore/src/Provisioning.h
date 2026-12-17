#pragma once
// Provisioning (docs/conception.md §4.1) : au premier démarrage, ou si le Wi-Fi
// enregistré est injoignable, l'objet ouvre un point d'accès "LEDPanel-XXXX"
// avec un portail captif pour saisir le Wi-Fi et l'IP de secours du serveur.
// Tout est conservé en NVS.

#include <Arduino.h>

namespace devicecore {

class Provisioning {
 public:
  // defaultServer : IP de secours proposée par défaut dans le portail.
  // Bloque jusqu'à la connexion Wi-Fi (portail ouvert 3 minutes, puis redémarrage).
  void begin(const char* defaultServer);

  // IP (ou nom) de secours du serveur, utilisée si mDNS ne trouve rien.
  String fallbackServer() const { return fallbackServer_; }

  // Oublie le Wi-Fi et l'IP de secours, puis redémarre sur le portail.
  void reset();

 private:
  String fallbackServer_;
};

}  // namespace devicecore

#include "Discovery.h"

#include <ESPmDNS.h>
#include <WiFi.h>

namespace devicecore {

void Discovery::begin(const String& hostname, const String& fallbackHost, uint16_t fallbackPort) {
  fallbackHost_ = fallbackHost;
  fallbackPort_ = fallbackPort;
#ifdef LEDPANEL_NO_MDNS
  // Simulation (Wokwi) : pas de multicast, adresse du serveur imposée.
  (void)hostname;
  started_ = false;
#else
  String name = hostname;
  name.toLowerCase();
  started_ = MDNS.begin(name.c_str());
  if (!started_) Serial.println("mDNS : démarrage impossible, IP de secours uniquement");
#endif
}

static bool sameSubnet(const IPAddress& a, const IPAddress& b, const IPAddress& mask) {
  return (uint32_t(a) & uint32_t(mask)) == (uint32_t(b) & uint32_t(mask));
}

bool Discovery::find(ServerAddress& out) {
  if (started_) {
    const int count = MDNS.queryService("ledpanel", "tcp");
    const IPAddress self = WiFi.localIP();
    const IPAddress mask = WiFi.subnetMask();
    for (int i = 0; i < count; ++i) {
      const IPAddress ip = MDNS.address(i);
      // Le PC peut avoir plusieurs interfaces : on garde celle de notre réseau.
      if (ip != IPAddress(0, 0, 0, 0) && sameSubnet(ip, self, mask)) {
        out.host = ip.toString();
        out.port = MDNS.port(i);
        out.viaMdns = true;
        return true;
      }
    }
    if (count > 0) Serial.printf("mDNS : %d serveur(s) trouvé(s), aucun sur notre réseau\n", count);
  }
  if (fallbackHost_.length() == 0) return false;
  out.host = fallbackHost_;
  out.port = fallbackPort_;
  out.viaMdns = false;
  return true;
}

}  // namespace devicecore

#include "Identity.h"

#include <esp_mac.h>

namespace devicecore {

static void readMac(uint8_t mac[6]) {
  // MAC de la station Wi-Fi, lisible même avant WiFi.begin().
  esp_read_mac(mac, ESP_MAC_WIFI_STA);
}

String deviceId(const char* kind) {
  uint8_t mac[6];
  readMac(mac);
  char id[32];
  snprintf(id, sizeof(id), "%s-%02X%02X%02X", kind, mac[3], mac[4], mac[5]);
  return String(id);
}

String shortSuffix() {
  uint8_t mac[6];
  readMac(mac);
  char suffix[5];
  snprintf(suffix, sizeof(suffix), "%02X%02X", mac[4], mac[5]);
  return String(suffix);
}

}  // namespace devicecore

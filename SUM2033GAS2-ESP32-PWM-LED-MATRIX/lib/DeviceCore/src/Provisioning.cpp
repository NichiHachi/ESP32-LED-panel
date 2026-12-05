#include "Provisioning.h"

#include <Preferences.h>
#include <WiFi.h>
#include <WiFiManager.h>

#include "Identity.h"

namespace devicecore {

#ifdef LEDPANEL_FIXED_WIFI_SSID
// Build de simulation (Wokwi) : réseau imposé, pas de portail captif possible.
#ifndef LEDPANEL_FIXED_WIFI_PASS
#define LEDPANEL_FIXED_WIFI_PASS ""
#endif
#ifndef LEDPANEL_FIXED_WIFI_CHANNEL
#define LEDPANEL_FIXED_WIFI_CHANNEL 0
#endif
void Provisioning::begin(const char* defaultServer) {
  fallbackServer_ = defaultServer;
  WiFi.mode(WIFI_STA);
  WiFi.setAutoReconnect(true);
  Serial.printf("Wi-Fi : connexion au réseau imposé \"%s\"", LEDPANEL_FIXED_WIFI_SSID);
  WiFi.begin(LEDPANEL_FIXED_WIFI_SSID, LEDPANEL_FIXED_WIFI_PASS, LEDPANEL_FIXED_WIFI_CHANNEL);
  while (WiFi.status() != WL_CONNECTED) {
    delay(250);
    Serial.print('.');
  }
  Serial.printf("\nWi-Fi connecté, IP %s\n", WiFi.localIP().toString().c_str());
}

void Provisioning::reset() {
  Serial.println("Réseau imposé à la compilation : rien à réinitialiser");
}
#else
static const char* kPrefsNamespace = "ledpanel";
static const char* kServerKey = "server";
static const uint32_t kPortalTimeoutS = 180;

void Provisioning::begin(const char* defaultServer) {
  Preferences prefs;
  prefs.begin(kPrefsNamespace, true);
  fallbackServer_ = prefs.getString(kServerKey, defaultServer);
  prefs.end();

  WiFi.mode(WIFI_STA);
  WiFi.setAutoReconnect(true);

  WiFiManager wm;
  wm.setConfigPortalTimeout(kPortalTimeoutS);
  wm.setConnectTimeout(30);
  wm.setTitle("LED Panel");
  WiFiManagerParameter serverParam("server", "IP de secours du serveur (si mDNS échoue)",
                                   fallbackServer_.c_str(), 63);
  wm.addParameter(&serverParam);
  bool saveRequested = false;
  wm.setSaveParamsCallback([&saveRequested]() { saveRequested = true; });
  wm.setSaveConfigCallback([&saveRequested]() { saveRequested = true; });

  const String apName = "LEDPanel-" + shortSuffix();
  Serial.printf("Wi-Fi : connexion au réseau enregistré (sinon portail \"%s\")\n", apName.c_str());
  if (!wm.autoConnect(apName.c_str())) {
    Serial.println("Wi-Fi : portail expiré sans configuration, redémarrage");
    delay(1000);
    ESP.restart();
  }

  if (saveRequested) {
    fallbackServer_ = serverParam.getValue();
    fallbackServer_.trim();
    Preferences rw;
    rw.begin(kPrefsNamespace, false);
    rw.putString(kServerKey, fallbackServer_);
    rw.end();
  }
  Serial.printf("Wi-Fi connecté à \"%s\", IP %s\n", WiFi.SSID().c_str(), WiFi.localIP().toString().c_str());
}

void Provisioning::reset() {
  Preferences prefs;
  prefs.begin(kPrefsNamespace, false);
  prefs.clear();
  prefs.end();
  WiFiManager wm;
  wm.resetSettings();
  delay(200);
  ESP.restart();
}
#endif

}  // namespace devicecore

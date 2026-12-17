#pragma once
// Identité automatique (docs/conception.md §4.1) : "<type>-<6 derniers hex de la MAC>".

#include <Arduino.h>

namespace devicecore {

// Ex. deviceId("panel") -> "panel-A1B2C3". Utilisable avant la connexion Wi-Fi.
String deviceId(const char* kind);

// 4 derniers caractères hexadécimaux de la MAC (nom du point d'accès du portail).
String shortSuffix();

}  // namespace devicecore

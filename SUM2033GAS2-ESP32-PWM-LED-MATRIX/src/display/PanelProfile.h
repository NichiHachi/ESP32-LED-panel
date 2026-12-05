#pragma once
// PanelProfile (docs/conception.md §4.2) : géométrie et réglages du driver de la
// dalle. Changer de dalle = changer de profil ; le serveur s'adapte grâce aux
// capacités annoncées dans le hello.

#include <Sum2033.h>

struct PanelProfile {
  const char* name;
  const char* driver;
  uint16_t panelWidth;   // une dalle
  uint16_t panelHeight;
  uint8_t chainLength;   // dalles chaînées horizontalement
  bool fourScan;
  Sum2033Config config;

  uint16_t width() const { return panelWidth * chainLength; }
  uint16_t height() const { return panelHeight; }
};

// Montage actuel : deux dalles 32×32 P6 1/4 scan (SUM2030GAS2) chaînées = 64×32.
inline PanelProfile sum2030TwoByThirtyTwo() {
  Sum2033Config cfg;
  cfg.pins.r1 = 18;
  cfg.pins.g1 = 8;
  cfg.pins.b1 = 17;
  cfg.pins.r2 = 16;
  cfg.pins.g2 = 1;
  cfg.pins.b2 = 15;
  cfg.pins.a = 7;
  cfg.pins.b = 48;
  cfg.pins.c = 6;
  cfg.pins.d = -1;  // pas de D/E en 32×32 four-scan
  cfg.pins.e = -1;
  cfg.pins.clk = 5;
  cfg.pins.lat = 21;
  cfg.pins.oe = 4;  // aussi GCLK

  cfg.brightness = 48;     // 0-63, remplacé par le "welcome" du serveur
  cfg.colorBits = 10;      // recommandé pour la stabilité
  cfg.gclkMultiplier = 8;  // le SUM2030 ne supporte que x8 (datasheet)
  cfg.clockHz = 4000000;   // horloge stable (4 MHz)
  cfg.scanField = 15;      // valeur trouvée pour le SUM2030
  return PanelProfile{"sum2030-2x32x32", "SUM2030", 32, 32, 2, true, cfg};
}

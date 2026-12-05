#pragma once
// Protocole WebSocket /ws/device (docs/conception.md §4.4).

#include <Arduino.h>
#include <ArduinoJson.h>

namespace devicecore {

struct DisplayCaps {
  uint16_t width;
  uint16_t height;
  uint8_t chain;
  const char* driver;
  uint32_t maxFps;
};

struct RemoteCaps {
  uint8_t buttons;
  bool pot;
};

namespace protocol {

// {"type":"hello","id":…,"kind":"display","fw":…,"caps":{width,height,chain,driver,max_fps}}
String helloDisplay(const String& id, const char* fw, const DisplayCaps& caps);
// {"type":"hello","id":…,"kind":"remote","fw":…,"caps":{buttons,pot}}
String helloRemote(const String& id, const char* fw, const RemoteCaps& caps);
// {"type":"ack"}
String ack();
// {"type":"input","action":…} / avec "value" pour le potentiomètre
String input(const char* action);
String input(const char* action, float value);

// Message texte reçu du serveur ("welcome", "brightness"…).
struct Incoming {
  String type;
  JsonDocument doc;
};

bool parse(const String& text, Incoming& out);

}  // namespace protocol
}  // namespace devicecore

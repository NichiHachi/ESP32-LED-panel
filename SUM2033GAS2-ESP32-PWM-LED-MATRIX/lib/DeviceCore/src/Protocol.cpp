#include "Protocol.h"

namespace devicecore {
namespace protocol {

static String serialize(const JsonDocument& doc) {
  String out;
  serializeJson(doc, out);
  return out;
}

String helloDisplay(const String& id, const char* fw, const DisplayCaps& caps) {
  JsonDocument doc;
  doc["type"] = "hello";
  doc["id"] = id;
  doc["kind"] = "display";
  doc["fw"] = fw;
  JsonObject c = doc["caps"].to<JsonObject>();
  c["width"] = caps.width;
  c["height"] = caps.height;
  c["chain"] = caps.chain;
  c["driver"] = caps.driver;
  c["max_fps"] = caps.maxFps;
  return serialize(doc);
}

String helloRemote(const String& id, const char* fw, const RemoteCaps& caps) {
  JsonDocument doc;
  doc["type"] = "hello";
  doc["id"] = id;
  doc["kind"] = "remote";
  doc["fw"] = fw;
  JsonObject c = doc["caps"].to<JsonObject>();
  c["buttons"] = caps.buttons;
  c["pot"] = caps.pot;
  return serialize(doc);
}

String ack() { return F("{\"type\":\"ack\"}"); }

String input(const char* action) {
  JsonDocument doc;
  doc["type"] = "input";
  doc["action"] = action;
  return serialize(doc);
}

String input(const char* action, float value) {
  JsonDocument doc;
  doc["type"] = "input";
  doc["action"] = action;
  doc["value"] = value;
  return serialize(doc);
}

bool parse(const String& text, Incoming& out) {
  if (deserializeJson(out.doc, text)) return false;
  const char* type = out.doc["type"];
  if (!type) return false;
  out.type = type;
  return true;
}

}  // namespace protocol
}  // namespace devicecore

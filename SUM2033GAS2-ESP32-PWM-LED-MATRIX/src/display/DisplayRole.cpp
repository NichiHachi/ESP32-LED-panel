#include "DisplayRole.h"

#include <esp_heap_caps.h>
#include <string.h>

using namespace devicecore;

DisplayRole::DisplayRole(const PanelProfile& profile)
    : profile_(profile),
      display_(profile.width(), profile.height(), profile.fourScan, profile.chainLength) {}

void DisplayRole::begin() {
  if (!display_.begin(profile_.config)) {
    while (true) {
      Serial.println("SUM2033 : initialisation impossible (config ou RAM interne insuffisante)");
      delay(1000);
    }
  }
  display_.fillScreen(0);
  display_.flip();
  Sum2033& panel = display_.panel();
  Serial.printf("Dalle %s : %ux%u, CLK %u Hz, rafraîchissement %.1f Hz, DMA %u octets\n", profile_.name,
                display_.width(), display_.height(), unsigned(panel.clockHz()), panel.refreshRate(),
                unsigned(panel.memoryUsage()));

  frameBytes_ = size_t(display_.width()) * display_.height() * 3;
  displayQueue_ = xQueueCreate(kPoolSize + 2, sizeof(Message));
  freeBuffers_ = xQueueCreate(kPoolSize, sizeof(uint8_t*));
  acks_ = xQueueCreate(kPoolSize + 2, sizeof(uint8_t));
  for (uint8_t*& buffer : pool_) {
    buffer = static_cast<uint8_t*>(heap_caps_malloc(frameBytes_, MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT));
    if (!buffer || !displayQueue_ || !freeBuffers_ || !acks_) {
      while (true) {
        Serial.println("FreeRTOS : files ou tampons de frames impossibles à allouer");
        delay(1000);
      }
    }
    xQueueSend(freeBuffers_, &buffer, 0);
  }
}

void DisplayRole::attach(ServerLink& link, Discovery& discovery, const String& id, const char* firmware) {
  link_ = &link;
  const DisplayCaps caps{uint16_t(display_.width()), uint16_t(display_.height()), profile_.chainLength, profile_.driver,
                         uint32_t(display_.panel().refreshRate() + 0.5f)};
  link.begin(discovery, [id, firmware, caps]() { return protocol::helloDisplay(id, firmware, caps); });

  // Tâche réseau : copie la frame et la confie à la tâche d'affichage.
  link.onBinary([this](const uint8_t* data, size_t length) {
    if (length != frameBytes_) {
      Serial.printf("Frame de %u octets ignorée (attendu %u)\n", unsigned(length), unsigned(frameBytes_));
      return;
    }
    uint8_t* buffer = nullptr;
    if (xQueueReceive(freeBuffers_, &buffer, 0) != pdTRUE) {
      // Plus de tampon : le serveur dépasse sa fenêtre. Pas d'ACK, il renverra.
      Serial.println("Frame ignorée : tous les tampons sont occupés");
      return;
    }
    memcpy(buffer, data, frameBytes_);
    const Message message{Kind::Frame, buffer, 0};
    if (xQueueSend(displayQueue_, &message, 0) != pdTRUE) xQueueSend(freeBuffers_, &buffer, 0);
  });

  link.onText([this](const protocol::Incoming& message) {
    if (message.type == "welcome" || message.type == "brightness") {
      const char* key = message.type == "welcome" ? "brightness" : "value";
      if (message.doc[key].isNull()) return;
      const Message command{Kind::Brightness, nullptr, message.doc[key].as<int>()};
      xQueueSend(displayQueue_, &command, pdMS_TO_TICKS(10));
    }
  });
}

void DisplayRole::flushAcks() {
  uint8_t token;
  while (xQueueReceive(acks_, &token, 0) == pdTRUE) {
    if (link_) link_->send(protocol::ack());
  }
}

void DisplayRole::startTask(UBaseType_t priority, BaseType_t core) {
  xTaskCreatePinnedToCore(taskEntry, "display", 4096, this, priority, nullptr, core);
}

void DisplayRole::taskEntry(void* self) {
  static_cast<DisplayRole*>(self)->run();
}

// Tâche d'affichage (actionneur) : attend une frame ou une commande ; sans rien
// à afficher et sans serveur, fait clignoter l'écran d'attente.
void DisplayRole::run() {
  Message message;
  while (true) {
    if (xQueueReceive(displayQueue_, &message, pdMS_TO_TICKS(kIdleBlinkMs)) != pdTRUE) {
      idleBlink();
      continue;
    }
    switch (message.kind) {
      case Kind::Frame:
        show(message.buffer);
        break;
      case Kind::Brightness:
        applyBrightness(message.value);
        break;
    }
  }
}

void DisplayRole::show(uint8_t* buffer) {
  uint8_t* fb = display_.buffer();
  if (fb) {
    memcpy(fb, buffer, frameBytes_);
    display_.flip();  // n'attend au plus qu'un rafraîchissement (~4 ms)
    hasFrame_ = true;
  }
  xQueueSend(freeBuffers_, &buffer, 0);
  const uint8_t token = 1;
  xQueueSend(acks_, &token, 0);  // la tâche réseau enverra l'ACK
}

void DisplayRole::applyBrightness(int value) {
  const uint8_t level = uint8_t(constrain(value, 0, 63));
  display_.panel().setBrightness(level);
  display_.panel().refresh();  // réapplique la frame courante avec la nouvelle luminosité
  Serial.printf("Luminosité %u/63\n", level);
}

void DisplayRole::idleBlink() {
  if (connected_.load() || hasFrame_) return;
  blinkOn_ = !blinkOn_;
  display_.fillScreen(0);
  if (blinkOn_) display_.setPixel(0, 0, 0, 0, 255);
  display_.flip();
}

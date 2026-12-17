#include "RemoteRole.h"

using namespace devicecore;

static const TickType_t kButtonPeriod = pdMS_TO_TICKS(5);
static const TickType_t kPotPeriod = pdMS_TO_TICKS(25);
static const TickType_t kDebounce = pdMS_TO_TICKS(30);
static const TickType_t kResetHold = pdMS_TO_TICKS(3000);
static const TickType_t kPotMinInterval = pdMS_TO_TICKS(100);  // 10 messages/s au plus
static const float kPotThreshold = 0.02f;                       // 2 %
static const int kPotSamples = 8;

RemoteRole::RemoteRole(const RemotePins& pins)
    : pins_(pins),
      buttons_{
          {pins.prev, "prev", true, true, 0, 0},
          {pins.next, "next", true, true, 0, 0},
          {pins.color, "cycle_color_mode", true, true, 0, 0},
          {pins.flipH, "toggle_flip_h", true, true, 0, 0},
          {pins.flipV, "toggle_flip_v", true, true, 0, 0},
          {pins.fit, "cycle_fit_mode", true, true, 0, 0},
      } {}

void RemoteRole::begin() {
  for (Button& b : buttons_) pinMode(b.pin, INPUT_PULLUP);
  pinMode(pins_.led, OUTPUT);
  analogReadResolution(12);
  events_ = xQueueCreate(16, sizeof(Event));
  Serial.printf("Télécommande : boutons %u/%u/%u/%u/%u/%u, potentiomètre GPIO%u\n", pins_.prev, pins_.next,
                pins_.color, pins_.flipH, pins_.flipV, pins_.fit, pins_.pot);
}

void RemoteRole::attach(ServerLink& link, Discovery& discovery, const String& id, const char* firmware) {
  link_ = &link;
  const RemoteCaps caps{6, true};
  link.begin(discovery, [id, firmware, caps]() { return protocol::helloRemote(id, firmware, caps); });
  link.onText([this](const protocol::Incoming& message) {
    if (message.type == "welcome") {
      Serial.println("Serveur : welcome reçu");
      rebaselinePot_.store(true);  // repart de la position actuelle, sans l'envoyer
    }
  });
}

void RemoteRole::startTasks() {
  xTaskCreatePinnedToCore(buttonsTask, "buttons", 3072, this, 2, nullptr, 1);
  xTaskCreatePinnedToCore(potTask, "pot", 3072, this, 1, nullptr, 1);
  xTaskCreatePinnedToCore(ledTask, "led", 2048, this, 1, nullptr, 1);
}

void RemoteRole::push(const Event& event) {
  if (xQueueSend(events_, &event, 0) != pdTRUE) Serial.println("File d'événements pleine : action perdue");
}

bool RemoteRole::flushEvents() {
  Event event;
  bool reset = false;
  while (xQueueReceive(events_, &event, 0) == pdTRUE) {
    if (!event.action) {
      reset = true;
      continue;
    }
    const String message = event.hasValue ? protocol::input(event.action, event.value) : protocol::input(event.action);
    if (!link_ || !link_->send(message)) Serial.printf("  %s non envoyé : pas de serveur\n", event.action);
  }
  return reset;
}

// --- Tâche capteur : boutons ---------------------------------------------------

void RemoteRole::buttonsTask(void* self) {
  auto* role = static_cast<RemoteRole*>(self);
  TickType_t wake = xTaskGetTickCount();
  while (true) {
    role->pollButtons();
    vTaskDelayUntil(&wake, kButtonPeriod);
  }
}

void RemoteRole::pollButtons() {
  const TickType_t now = xTaskGetTickCount();
  for (Button& b : buttons_) {
    const bool level = digitalRead(b.pin);
    if (level != b.lastRead) {
      b.lastRead = level;
      b.changedAt = now;
    }
    if (now - b.changedAt < kDebounce || level == b.stable) {
      // Appui long sur Fit : réinitialisation du Wi-Fi.
      if (!b.stable && b.pin == pins_.fit && b.pressedAt && now - b.pressedAt > kResetHold) {
        b.pressedAt = 0;
        push({nullptr, 0.0f, false});
      }
      continue;
    }
    b.stable = level;
    if (!level) {  // front descendant = appui (pull-up)
      b.pressedAt = now;
      Serial.printf("Bouton %s\n", b.action);
      push({b.action, 0.0f, false});
    } else {
      b.pressedAt = 0;
    }
  }
}

// --- Tâche capteur : potentiomètre -----------------------------------------------

void RemoteRole::potTask(void* self) {
  auto* role = static_cast<RemoteRole*>(self);
  TickType_t wake = xTaskGetTickCount();
  while (true) {
    if (role->connected_.load()) role->pollPot();
    vTaskDelayUntil(&wake, kPotPeriod);
  }
}

float RemoteRole::readPot() {
  uint32_t sum = 0;
  for (int i = 0; i < kPotSamples; ++i) sum += analogRead(pins_.pot);
  return float(sum) / kPotSamples / 4095.0f;
}

void RemoteRole::pollPot() {
  const TickType_t now = xTaskGetTickCount();
  const float value = readPot();
  // Après un "welcome", on mémorise la position sans l'envoyer : on ne change
  // pas la luminosité du panneau juste parce que la télécommande se connecte.
  if (rebaselinePot_.exchange(false)) {
    lastSentPot_ = value;
    lastPotSend_ = now;
    return;
  }
  if (now - lastPotSend_ < kPotMinInterval || fabsf(value - lastSentPot_) < kPotThreshold) return;
  lastSentPot_ = value;
  lastPotSend_ = now;
  const float rounded = roundf(value * 100.0f) / 100.0f;
  Serial.printf("Potentiomètre %.0f %%\n", rounded * 100.0f);
  push({"brightness", rounded, true});
}

// --- Tâche actionneur : LED d'état -----------------------------------------------

void RemoteRole::ledTask(void* self) {
  auto* role = static_cast<RemoteRole*>(self);
  bool on = false;
  while (true) {
    if (role->connected_.load()) {
      digitalWrite(role->pins_.led, HIGH);
      vTaskDelay(pdMS_TO_TICKS(100));
    } else {
      on = !on;
      digitalWrite(role->pins_.led, on ? HIGH : LOW);
      vTaskDelay(pdMS_TO_TICKS(300));
    }
  }
}

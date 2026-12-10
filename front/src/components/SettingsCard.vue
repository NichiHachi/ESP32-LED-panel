<script setup lang="ts">
import { computed, ref } from "vue";
import RangeSlider from "./RangeSlider.vue";
import SegmentedControl from "./SegmentedControl.vue";
import ToggleSwitch from "./ToggleSwitch.vue";
import {
  COLOR_MODES,
  DEFAULT_OPTIONS,
  FIT_MODES,
  useAppStore,
} from "@/stores/app";
import { hexToRgb, rgbToHex } from "@/format";
import type { RenderOptions, Rotation } from "@/types";

const store = useAppStore();
const advancedOpen = ref(true);

const disabled = computed(() => !store.displayOnline);
const options = computed<RenderOptions>(
  () => store.display?.options ?? DEFAULT_OPTIONS,
);

/** v-model sur une option : lit l'état du store, écrit via updateOptions. */
function option<K extends keyof RenderOptions>(key: K) {
  return computed<RenderOptions[K]>({
    get: () => options.value[key],
    set: (value) =>
      store.updateOptions({ [key]: value } as Partial<RenderOptions>),
  });
}

const colorMode = option("color_mode");
const fitMode = option("fit_mode");
const flipH = option("flip_horizontal");
const flipV = option("flip_vertical");
const contrast = option("contrast");
const gamma = option("gamma");
const rotation = option("rotation_deg");
const background = computed({
  get: () => rgbToHex(options.value.background_color),
  set: (hex: string) =>
    store.updateOptions({ background_color: hexToRgb(hex) }),
});

const brightness = computed({
  get: () => Math.round(store.brightness * 100),
  set: (percent: number) => store.setBrightness(percent / 100),
});

const rotations: { value: Rotation; label: string }[] = [
  { value: 0, label: "0°" },
  { value: 90, label: "90°" },
  { value: 180, label: "180°" },
  { value: 270, label: "270°" },
];
</script>

<template>
  <section
    class="card settings-card"
    data-testid="settings-card"
    aria-labelledby="settings-title"
  >
    <div class="card-head">
      <h2 id="settings-title" class="card-title">Réglages d'affichage</h2>
      <button
        type="button"
        class="link-btn"
        :disabled="disabled"
        data-testid="btn-reset"
        @click="store.resetOptions()"
      >
        ↺ Réinitialiser
      </button>
    </div>

    <div class="group">
      <div class="field-row">
        <span class="field-label">Luminosité</span>
        <span class="field-value" data-testid="brightness-value"
          >{{ brightness }} %</span
        >
      </div>
      <RangeSlider
        v-model="brightness"
        class="slider"
        :min="0"
        :max="100"
        :step="1"
        label="Luminosité"
        :disabled="disabled"
        data-testid="brightness-slider"
      />
    </div>

    <div class="group">
      <div class="field-row">
        <span class="field-label">Mode couleur</span>
        <span class="field-hint">bouton « Couleur »</span>
      </div>
      <SegmentedControl
        v-model="colorMode"
        class="control"
        :options="COLOR_MODES"
        label="Mode couleur"
        :disabled="disabled"
        data-testid="color-mode"
      />
    </div>

    <div class="group">
      <div class="field-row">
        <span class="field-label">Ajustement</span>
        <span class="field-hint">bouton « Fit »</span>
      </div>
      <SegmentedControl
        v-model="fitMode"
        class="control"
        :options="FIT_MODES"
        label="Ajustement"
        :disabled="disabled"
        data-testid="fit-mode"
      />
    </div>

    <div class="toggles">
      <ToggleSwitch
        v-model="flipH"
        label="Miroir horizontal"
        :disabled="disabled"
        data-testid="flip-h"
      />
      <ToggleSwitch
        v-model="flipV"
        label="Miroir vertical"
        :disabled="disabled"
        data-testid="flip-v"
      />
    </div>

    <div class="advanced">
      <button
        type="button"
        class="link-btn advanced-toggle"
        :aria-expanded="advancedOpen"
        aria-controls="advanced-panel"
        @click="advancedOpen = !advancedOpen"
      >
        <span class="chevron" :class="{ closed: !advancedOpen }">▾</span>&nbsp;
        Avancé
      </button>

      <div v-show="advancedOpen" id="advanced-panel" class="advanced-grid">
        <div class="mini">
          <div class="field-row">
            <span class="mini-label">Contraste</span>
            <span class="mini-label">{{ contrast.toFixed(1) }}</span>
          </div>
          <RangeSlider
            v-model="contrast"
            :min="0"
            :max="2"
            :step="0.1"
            label="Contraste"
            :disabled="disabled"
          />
        </div>
        <div class="mini">
          <div class="field-row">
            <span class="mini-label">Gamma</span>
            <span class="mini-label">{{ gamma.toFixed(1) }}</span>
          </div>
          <RangeSlider
            v-model="gamma"
            :min="0.2"
            :max="3"
            :step="0.1"
            label="Gamma"
            :disabled="disabled"
          />
        </div>
        <div class="mini">
          <span class="mini-label">Rotation</span>
          <SegmentedControl
            v-model="rotation"
            class="mini-control"
            :options="rotations"
            label="Rotation"
            size="sm"
            :disabled="disabled"
          />
        </div>
        <div class="mini">
          <span class="mini-label">Couleur de fond</span>
          <label class="color-field">
            <input
              v-model="background"
              type="color"
              class="swatch"
              :disabled="disabled"
              aria-label="Couleur de fond"
            />
            <span class="color-hex">{{ background }}</span>
          </label>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.settings-card .card-head {
  margin-bottom: 22px;
}

.group + .group {
  margin-top: 20px;
}

.slider {
  margin-top: 8px;
}

.sync-note {
  margin: 10px 0 0;
  padding: 6px 10px;
  border-radius: 7px;
  background: var(--accent-tint);
  color: var(--accent);
  font-size: 11px;
}

.control {
  margin-top: 10px;
}

.toggles {
  margin-top: 16px;
  padding-bottom: 12px;
  border-bottom: 1px solid var(--line);
}

.advanced {
  margin-top: 18px;
}

.advanced-toggle {
  font-size: 13px;
}

.chevron {
  display: inline-block;
  transition: transform 0.15s;
}

.chevron.closed {
  transform: rotate(-90deg);
}

.advanced-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 16px 24px;
  margin-top: 14px;
}

.mini {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
}

.mini-label {
  color: var(--muted);
  font-size: 12px;
}

.color-field {
  display: flex;
  align-items: center;
  gap: 10px;
  height: 30px;
}

.swatch {
  width: 30px;
  height: 30px;
  padding: 0;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: none;
  cursor: pointer;
  overflow: hidden;
}

.swatch::-webkit-color-swatch-wrapper {
  padding: 0;
}

.swatch::-webkit-color-swatch {
  border: 0;
  border-radius: 6px;
}

.swatch::-moz-color-swatch {
  border: 0;
  border-radius: 6px;
}

.color-hex {
  font-size: 12px;
}

@media (max-width: 420px) {
  .advanced-grid {
    grid-template-columns: 1fr;
  }
}
</style>

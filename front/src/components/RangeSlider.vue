<script setup lang="ts">
import { computed } from 'vue'

const props = defineProps<{ min: number; max: number; step: number; label: string; disabled?: boolean }>()
const model = defineModel<number>({ required: true })

const fill = computed(() => `${((model.value - props.min) / (props.max - props.min)) * 100}%`)
</script>

<template>
  <input
    v-model.number="model"
    class="range"
    type="range"
    :min="min"
    :max="max"
    :step="step"
    :aria-label="label"
    :disabled="disabled"
    :style="{ '--fill': fill }"
  />
</template>

<style scoped>
.range {
  --thumb: 18px;
  display: block;
  width: 100%;
  height: var(--thumb);
  margin: 0;
  background: transparent;
  appearance: none;
  -webkit-appearance: none;
  cursor: pointer;
}

.range:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}

.range::-webkit-slider-runnable-track {
  height: 6px;
  border-radius: 3px;
  background: linear-gradient(to right, var(--accent) var(--fill), var(--track) var(--fill));
}

.range::-moz-range-track {
  height: 6px;
  border-radius: 3px;
  background: var(--track);
}

.range::-moz-range-progress {
  height: 6px;
  border-radius: 3px;
  background: var(--accent);
}

.range::-webkit-slider-thumb {
  -webkit-appearance: none;
  width: var(--thumb);
  height: var(--thumb);
  margin-top: -6px;
  border: 2px solid var(--accent);
  border-radius: 50%;
  background: var(--card);
}

.range::-moz-range-thumb {
  width: 14px;
  height: 14px;
  border: 2px solid var(--accent);
  border-radius: 50%;
  background: var(--card);
}

.range:focus-visible {
  outline: none;
}

.range:focus-visible::-webkit-slider-thumb {
  box-shadow: 0 0 0 4px var(--accent-soft);
}
</style>

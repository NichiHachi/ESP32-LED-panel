<script setup lang="ts">
import { computed } from 'vue'
import type { RemoteAction } from '@/types'

const props = defineProps<{ lastAction: RemoteAction | null; brightness: number }>()

const buttons: { action: RemoteAction; icon: string; label: string }[] = [
  { action: 'prev', icon: '◀', label: 'Préc.' },
  { action: 'next', icon: '▶', label: 'Suiv.' },
  { action: 'cycle_color_mode', icon: '◐', label: 'Couleur' },
  { action: 'toggle_flip_h', icon: '⇆', label: 'Miroir H' },
  { action: 'toggle_flip_v', icon: '⇅', label: 'Miroir V' },
  { action: 'cycle_fit_mode', icon: '⤢', label: 'Fit' },
]

/** Angle de l'aiguille du potentiomètre : -135° (0 %) à +135° (100 %). */
const knobAngle = computed(() => -135 + 270 * Math.min(Math.max(props.brightness, 0), 1))
</script>

<template>
  <div class="commands" data-testid="remote-commands">
    <div
      v-for="b in buttons"
      :key="b.action"
      class="command"
      :class="{ 'is-active': lastAction === b.action }"
      :data-action="b.action"
    >
      <span class="key" aria-hidden="true">{{ b.icon }}</span>
      <span class="label">{{ b.label }}</span>
    </div>
    <div class="command pot" :class="{ 'is-active': lastAction === 'brightness' }" data-action="brightness">
      <span class="knob" aria-hidden="true">
        <span class="needle" :style="{ transform: `rotate(${knobAngle}deg)` }" />
      </span>
      <span class="label">Luminosité</span>
    </div>
  </div>
</template>

<style scoped>
.commands {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 18px 30px;
  padding: 18px 22px 14px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: #f8f9fc;
}

.command {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  width: 40px;
}

.key {
  display: grid;
  place-items: center;
  width: 40px;
  height: 40px;
  border: 2px solid #c9ccd8;
  border-radius: 50%;
  background: var(--card);
  font-size: 14px;
  font-weight: 700;
  transition:
    background-color 0.15s,
    border-color 0.15s,
    color 0.15s;
}

.label {
  color: var(--muted);
  font-size: 11px;
  white-space: nowrap;
}

.command.is-active .key {
  border-color: var(--accent);
  background: var(--accent);
  color: #fff;
}

.command.is-active .label {
  color: var(--accent);
  font-weight: 700;
}

.pot {
  width: 56px;
  margin-left: 10px;
}

.knob {
  position: relative;
  width: 48px;
  height: 48px;
  border: 2px solid #c9ccd8;
  border-radius: 50%;
  background: var(--card);
}

.pot.is-active .knob {
  border-color: var(--accent);
}

.needle {
  position: absolute;
  left: calc(50% - 1.5px);
  bottom: 50%;
  width: 3px;
  height: 18px;
  border-radius: 2px;
  background: var(--accent);
  transform-origin: 50% 100%;
}
</style>

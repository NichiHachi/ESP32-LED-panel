<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import RangeSlider from './RangeSlider.vue'
import { useAppStore } from '@/stores/app'

/** Envoi au panneau pendant le glissé : au plus toutes les 200 ms. */
const SEND_INTERVAL_MS = 200

const store = useAppStore()
const position = ref(0)
const dragging = ref(false)
let lastSent = 0
let pendingTimer: ReturnType<typeof setTimeout> | undefined
let frame = 0

const duration = computed(() => store.playbackClock?.durationMs ?? 0)

/** Position courante selon l'horloge du panneau. */
function clockPosition(): number {
  const clock = store.playbackClock
  if (!clock || clock.durationMs <= 0) return 0
  const elapsed = clock.pausedAtMs ?? Date.now() - clock.epochMs
  return ((elapsed % clock.durationMs) + clock.durationMs) % clock.durationMs
}

// Suit l'horloge en continu, sauf pendant que l'utilisateur tient le curseur.
function tick() {
  if (!dragging.value) position.value = clockPosition()
  frame = requestAnimationFrame(tick)
}

function send(value: number) {
  clearTimeout(pendingTimer)
  lastSent = Date.now()
  store.seek(value)
}

/** Pendant le glissé : aperçu immédiat, panneau mis à jour régulièrement. */
function onInput(value: number) {
  dragging.value = true
  position.value = value
  const wait = SEND_INTERVAL_MS - (Date.now() - lastSent)
  if (wait <= 0) {
    send(value)
  } else {
    store.seek(value, false)
    clearTimeout(pendingTimer)
    pendingTimer = setTimeout(() => send(position.value), wait)
  }
}

/** Relâchement : position finale envoyée. */
function onRelease() {
  if (!dragging.value) return
  send(position.value)
  dragging.value = false
}

const model = computed({
  get: () => Math.round(position.value),
  set: onInput,
})

function format(ms: number): string {
  const tenths = Math.floor(ms / 100)
  const minutes = Math.floor(tenths / 600)
  const seconds = Math.floor((tenths % 600) / 10)
  return `${minutes}:${String(seconds).padStart(2, '0')},${tenths % 10}`
}

onMounted(() => (frame = requestAnimationFrame(tick)))
onBeforeUnmount(() => {
  cancelAnimationFrame(frame)
  clearTimeout(pendingTimer)
})
</script>

<template>
  <div class="seek" data-testid="seek-bar">
    <span class="time" data-testid="seek-position">{{ format(position) }}</span>
    <RangeSlider
      v-model="model"
      class="slider"
      :min="0"
      :max="Math.max(duration - 1, 1)"
      :step="10"
      label="Position dans l'animation"
      data-testid="seek-slider"
      @change="onRelease"
      @pointerup="onRelease"
      @keyup="onRelease"
    />
    <span class="time" data-testid="seek-duration">{{ format(duration) }}</span>
  </div>
</template>

<style scoped>
.seek {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 14px;
  padding: 0 18px;
}

.slider {
  flex: 1;
  min-width: 0;
}

.time {
  min-width: 52px;
  color: var(--muted);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.time:last-child {
  text-align: right;
}

@media (max-width: 760px) {
  .seek {
    padding: 0;
  }
}
</style>

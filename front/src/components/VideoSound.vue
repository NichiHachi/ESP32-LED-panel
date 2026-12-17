<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import RangeSlider from './RangeSlider.vue'
import { useAppStore } from '@/stores/app'
import { api } from '@/api/client'

/**
 * Son de la vidéo affichée, joué par le navigateur en phase avec l'horloge du
 * panneau (pause, saut, barre de progression). Réglage propre à chaque
 * appareil : rien n'est envoyé au serveur.
 */

/** Au-delà : saut direct dans la piste. */
const SEEK_DRIFT_MS = 300
/** En deçà : rien à corriger. Entre les deux : vitesse ajustée de ±3 % (inaudible). */
const SMALL_DRIFT_MS = 40
const SYNC_INTERVAL_MS = 200
const STORAGE_KEY = 'led-panel.sound'

const store = useAppStore()
const audio = ref<HTMLAudioElement | null>(null)

function loadPrefs(): { enabled: boolean; volume: number } {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '{}')
    return {
      enabled: saved.enabled === true,
      volume: typeof saved.volume === 'number' ? Math.min(Math.max(saved.volume, 0), 100) : 80,
    }
  } catch {
    return { enabled: false, volume: 80 }
  }
}

const prefs = loadPrefs()
const enabled = ref(prefs.enabled)
const volume = ref(prefs.volume)
/** Le navigateur a refusé la lecture automatique (aucun clic depuis le chargement). */
const blocked = ref(false)

function savePrefs() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify({ enabled: enabled.value, volume: volume.value }))
  } catch {
    /* stockage indisponible (navigation privée) : réglage gardé pour la session */
  }
}

const src = computed(() => {
  const media = store.currentMedia
  return media?.video?.audio ? api.audioUrl(media.id) : null
})

function play(el: HTMLAudioElement) {
  el.play().then(
    () => (blocked.value = false),
    (e: unknown) => {
      if (e instanceof DOMException && e.name === 'NotAllowedError') blocked.value = true
    },
  )
}

/** Cale la piste sur l'horloge du panneau. */
function sync() {
  const el = audio.value
  if (!el) return
  const clock = store.playbackClock
  if (!enabled.value || !src.value || !clock || clock.durationMs <= 0 || !store.displayOnline) {
    if (!el.paused) el.pause()
    return
  }
  const elapsed = clock.pausedAtMs ?? Date.now() - clock.epochMs
  const target = ((elapsed % clock.durationMs) + clock.durationMs) % clock.durationMs
  const trackMs = Number.isFinite(el.duration) ? el.duration * 1000 : Infinity
  // Piste plus courte que l'image : silence jusqu'au tour suivant.
  if (clock.pausedAtMs !== null || target >= trackMs) {
    if (!el.paused) el.pause()
    if (el.readyState >= 1 && Math.abs(el.currentTime * 1000 - Math.min(target, trackMs)) > SMALL_DRIFT_MS)
      el.currentTime = Math.min(target, trackMs) / 1000
    return
  }
  let drift = target - el.currentTime * 1000
  if (drift > clock.durationMs / 2) drift -= clock.durationMs
  if (drift < -clock.durationMs / 2) drift += clock.durationMs
  if (Math.abs(drift) > SEEK_DRIFT_MS) {
    el.currentTime = target / 1000
    el.playbackRate = 1
  } else if (Math.abs(drift) > SMALL_DRIFT_MS) {
    el.playbackRate = drift > 0 ? 1.03 : 0.97
  } else {
    el.playbackRate = 1
  }
  if (el.paused) play(el)
}

/** Clic : autorise aussi la lecture auprès du navigateur. */
function toggle() {
  enabled.value = !enabled.value
  savePrefs()
  const el = audio.value
  if (!el) return
  if (enabled.value) {
    sync()
    if (el.paused && store.playbackClock?.pausedAtMs === null) play(el)
  } else {
    el.pause()
    blocked.value = false
  }
}

watch(volume, (v) => {
  if (audio.value) audio.value.volume = v / 100
  savePrefs()
})

watch(audio, (el) => {
  if (el) el.volume = volume.value / 100
})

// Changement de média ou de position : resynchronisation immédiate.
watch([src, () => store.playbackClock], () => queueMicrotask(sync))

let timer: ReturnType<typeof setInterval> | undefined
onMounted(() => (timer = setInterval(sync, SYNC_INTERVAL_MS)))
onBeforeUnmount(() => {
  clearInterval(timer)
  audio.value?.pause()
})
</script>

<template>
  <div v-if="src" class="sound" data-testid="video-sound">
    <button
      type="button"
      class="btn btn-outline sound-btn"
      :class="{ 'is-active': enabled }"
      :aria-pressed="enabled"
      :aria-label="enabled ? 'Couper le son' : 'Activer le son'"
      :title="enabled ? 'Couper le son' : 'Activer le son'"
      data-testid="sound-toggle"
      @click="toggle"
    >
      <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
        <path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z" fill="currentColor" />
        <g v-if="enabled" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
          <path d="M15.5 9a4 4 0 0 1 0 6" />
          <path d="M18 6.5a7.5 7.5 0 0 1 0 11" />
        </g>
        <g v-else fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
          <path d="M16 9.5l5 5M21 9.5l-5 5" />
        </g>
      </svg>
    </button>
    <RangeSlider
      v-model="volume"
      class="volume"
      :min="0"
      :max="100"
      :step="1"
      label="Volume du son"
      :disabled="!enabled"
      data-testid="sound-volume"
    />
    <span class="level" :class="{ off: !enabled }" data-testid="sound-level">{{ enabled ? `${volume} %` : 'Son coupé' }}</span>
    <button v-if="enabled && blocked" type="button" class="link-btn" data-testid="sound-blocked" @click="audio && play(audio)">
      Autoriser le son
    </button>
    <audio ref="audio" :src="src" preload="auto" data-testid="sound-audio" />
  </div>
</template>

<style scoped>
.sound {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-top: 10px;
  padding: 0 18px;
}

.sound-btn {
  flex: none;
  width: 42px;
  padding: 0;
}

.volume {
  flex: 0 1 180px;
  min-width: 80px;
}

.level {
  min-width: 70px;
  color: var(--text);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.level.off {
  color: var(--muted);
}

@media (max-width: 760px) {
  .sound {
    padding: 0;
  }

  .volume {
    flex: 1;
  }
}
</style>

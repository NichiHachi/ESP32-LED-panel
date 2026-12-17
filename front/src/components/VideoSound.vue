<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import RangeSlider from './RangeSlider.vue'
import ToggleSwitch from './ToggleSwitch.vue'
import { useAppStore } from '@/stores/app'
import { api } from '@/api/client'

/**
 * Son de la vidéo affichée, joué par le navigateur en phase avec l'horloge du
 * panneau (pause, saut, barre de progression). Réglage propre à chaque
 * appareil : rien n'est envoyé au serveur.
 *
 * Le bitcrush est calculé par le serveur à partir de la piste m4a : baisser la
 * résolution (`bits`) et sous-échantillonner (`downsample`) dégrade le son
 * petit à petit. Le lecteur reste calé sur le panneau entre deux réglages.
 */

/** Au-delà : saut direct dans la piste. */
const SEEK_DRIFT_MS = 300
/** En deçà : rien à corriger. Entre les deux : vitesse ajustée de ±3 % (inaudible). */
const SMALL_DRIFT_MS = 40
const SYNC_INTERVAL_MS = 200
/** Les curseurs de bitcrush relancent un calcul serveur : on attend qu'ils s'arrêtent. */
const APPLY_DELAY_MS = 250
const STORAGE_KEY = 'led-panel.sound'

/** 4 à 64 bits (au-delà de 24 bits, le son n'est plus modifié). */
const BITS = { min: 4, max: 64, default: 8 }
const DOWNSAMPLE = { min: 1, max: 32, default: 4 }

const store = useAppStore()
const audio = ref<HTMLAudioElement | null>(null)

function clampInt(value: unknown, min: number, max: number, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value) ? Math.min(Math.max(Math.round(value), min), max) : fallback
}

function loadPrefs() {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '{}')
    return {
      enabled: saved.enabled === true,
      volume: clampInt(saved.volume, 0, 100, 80),
      crush: saved.crush === true,
      bits: clampInt(saved.bits, BITS.min, BITS.max, BITS.default),
      downsample: clampInt(saved.downsample, DOWNSAMPLE.min, DOWNSAMPLE.max, DOWNSAMPLE.default),
    }
  } catch {
    return { enabled: false, volume: 80, crush: false, bits: BITS.default, downsample: DOWNSAMPLE.default }
  }
}

const prefs = loadPrefs()
const enabled = ref(prefs.enabled)
const volume = ref(prefs.volume)
const crushEnabled = ref(prefs.crush)
const bits = ref(prefs.bits)
const downsample = ref(prefs.downsample)
/** Réglages effectivement demandés au serveur (après l'arrêt des curseurs). */
const applied = ref({ bits: prefs.bits, downsample: prefs.downsample })
/** Le navigateur a refusé la lecture automatique (aucun clic depuis le chargement). */
const blocked = ref(false)

let applyTimer: ReturnType<typeof setTimeout> | undefined

function savePrefs() {
  try {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        enabled: enabled.value,
        volume: volume.value,
        crush: crushEnabled.value,
        bits: bits.value,
        downsample: downsample.value,
      }),
    )
  } catch {
    /* stockage indisponible (navigation privée) : réglage gardé pour la session */
  }
}

const hasAudio = computed(() => !!store.currentMedia?.video?.audio)

const src = computed(() => {
  const media = store.currentMedia
  if (!media?.video?.audio) return null
  return crushEnabled.value
    ? api.bitcrushAudioUrl(media.id, applied.value.bits, applied.value.downsample)
    : api.audioUrl(media.id)
})

/** Évite de télécharger un WAV bitcrushé tant que le son est coupé. */
const preload = computed(() => (enabled.value ? 'auto' : 'none'))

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

watch([bits, downsample], () => {
  savePrefs()
  clearTimeout(applyTimer)
  if (!crushEnabled.value) {
    applied.value = { bits: bits.value, downsample: downsample.value }
    return
  }
  applyTimer = setTimeout(() => {
    applied.value = { bits: bits.value, downsample: downsample.value }
  }, APPLY_DELAY_MS)
})

watch(crushEnabled, (on) => {
  savePrefs()
  clearTimeout(applyTimer)
  // À l'activation, on applique tout de suite les curseurs (sans attendre).
  if (on) applied.value = { bits: bits.value, downsample: downsample.value }
})

watch(enabled, savePrefs)

watch(audio, (el) => {
  if (el) el.volume = volume.value / 100
})

// Changement de média, de réglage ou de position : resynchronisation immédiate.
watch([src, () => store.playbackClock], () => queueMicrotask(sync))

let timer: ReturnType<typeof setInterval> | undefined
onMounted(() => (timer = setInterval(sync, SYNC_INTERVAL_MS)))
onBeforeUnmount(() => {
  clearInterval(timer)
  clearTimeout(applyTimer)
  audio.value?.pause()
})
</script>

<template>
  <div v-if="hasAudio" class="sound" data-testid="video-sound">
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

    <div class="crush" data-testid="bitcrush">
      <ToggleSwitch v-model="crushEnabled" label="Bitcrush" :disabled="!enabled" data-testid="bitcrush-toggle" />
      <template v-if="crushEnabled">
        <div class="crush-control">
          <span class="crush-label">Résolution <b>{{ bits }} bits</b></span>
          <RangeSlider
            v-model="bits"
            :min="BITS.min"
            :max="BITS.max"
            :step="1"
            label="Résolution du bitcrush (bits)"
            :disabled="!enabled"
            data-testid="bitcrush-bits"
          />
        </div>
        <div class="crush-control">
          <span class="crush-label">Sous-échantillonnage <b>1/{{ downsample }}</b></span>
          <RangeSlider
            v-model="downsample"
            :min="DOWNSAMPLE.min"
            :max="DOWNSAMPLE.max"
            :step="1"
            label="Sous-échantillonnage du bitcrush"
            :disabled="!enabled"
            data-testid="bitcrush-downsample"
          />
        </div>
      </template>
    </div>

    <audio
      ref="audio"
      :src="src ?? undefined"
      :preload="preload"
      data-testid="sound-audio"
      @loadedmetadata="sync"
      @canplay="sync"
    />
  </div>
</template>

<style scoped>
.sound {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 12px;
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

.crush {
  display: flex;
  flex: 1 1 100%;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 18px;
  padding-top: 6px;
  border-top: 1px solid var(--line);
}

.crush :deep(.toggle-row) {
  gap: 10px;
  min-height: 32px;
  font-weight: 600;
}

.crush-control {
  display: flex;
  flex: 1 1 160px;
  flex-direction: column;
  gap: 2px;
  max-width: 240px;
}

.crush-label {
  color: var(--muted);
  font-size: 11px;
  white-space: nowrap;
}

.crush-label b {
  color: var(--text);
  font-variant-numeric: tabular-nums;
}

@media (max-width: 760px) {
  .sound {
    padding: 0;
  }

  .volume {
    flex: 1;
  }

  .crush-control {
    max-width: none;
  }
}
</style>

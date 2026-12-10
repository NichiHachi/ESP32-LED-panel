<script setup lang="ts">
import { computed } from 'vue'
import LedMatrix from './LedMatrix.vue'
import SeekBar from './SeekBar.vue'
import VideoSound from './VideoSound.vue'
import { useAppStore } from '@/stores/app'
import { mediaSummary } from '@/format'

const store = useAppStore()

const caps = computed(() => store.display?.caps)
const meta = computed(() =>
  caps.value ? `${caps.value.width} × ${caps.value.height} · ${caps.value.driver} · ${caps.value.max_fps} Hz` : '',
)
const disabled = computed(() => !store.displayOnline)
const showSeek = computed(
  () => store.displayOnline && !!store.currentMedia?.animated && (store.playbackClock?.durationMs ?? 0) > 0,
)
const hasMedia = computed(() => store.media.length > 0)
</script>

<template>
  <section class="card panel-card" data-testid="panel-card" aria-labelledby="panel-title">
    <div class="card-head">
      <h2 id="panel-title" class="card-title">{{ store.display?.name ?? 'Panneau LED' }}</h2>
      <span class="card-meta">{{ meta }}</span>
    </div>

    <div class="matrix-area">
      <LedMatrix
        :src="store.previewUrl"
        :width="caps?.width ?? 64"
        :height="caps?.height ?? 32"
        :brightness="store.brightness"
        :paused="store.display?.paused ?? false"
        :clock="store.playbackClock"
        :online="store.displayOnline"
      />
    </div>

    <!-- Barre de progression : animations (GIF, MP4) sur un panneau en ligne. -->
    <SeekBar v-if="showSeek" />
    <!-- Son de la vidéo, joué par le navigateur (vidéo avec bande son uniquement). -->
    <VideoSound />

    <div class="now-playing">
      <div class="media-info">
        <template v-if="store.currentMedia">
          <p class="media-name" data-testid="current-media">{{ store.currentMedia.name }}</p>
          <p class="media-summary">{{ mediaSummary(store.currentMedia) }}</p>
        </template>
        <template v-else>
          <p class="media-name">Aucun média</p>
          <p class="media-summary">Choisissez une image dans la galerie</p>
        </template>
      </div>

      <div class="nav">
        <button
          type="button"
          class="btn btn-outline nav-btn"
          :disabled="disabled || !hasMedia"
          data-testid="btn-prev"
          @click="store.command('prev')"
        >
          ◀&nbsp; Précédente
        </button>
        <span class="position" data-testid="gallery-position">
          {{ store.galleryPosition ? `${store.galleryPosition.index} / ${store.galleryPosition.total}` : '– / –' }}
        </span>
        <button
          type="button"
          class="btn btn-outline nav-btn"
          :disabled="disabled || !hasMedia"
          data-testid="btn-next"
          @click="store.command('next')"
        >
          Suivante &nbsp;▶
        </button>
      </div>

      <button
        type="button"
        class="btn btn-primary pause-btn"
        :disabled="disabled || !store.currentMedia?.animated"
        data-testid="btn-pause"
        @click="store.togglePause()"
      >
        {{ store.display?.paused ? '▶  Lecture' : '⏸  Pause' }}
      </button>
    </div>
  </section>
</template>

<style scoped>
.panel-card {
  display: flex;
  flex-direction: column;
}

.matrix-area {
  padding: 10px 18px 0;
}

.now-playing {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
  align-items: center;
  gap: 16px;
  margin-top: 18px;
}

.media-info {
  min-width: 0;
}

.media-name {
  margin: 0;
  font-size: 18px;
  font-weight: 700;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.media-summary {
  margin: 2px 0 0;
  color: var(--muted);
  font-size: 12px;
}

.nav {
  display: flex;
  align-items: center;
  gap: 10px;
}

.nav-btn {
  width: 120px;
  padding: 0;
}

.position {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 44px;
  height: 30px;
  padding: 0 6px;
  border-radius: 8px;
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 700;
  white-space: nowrap;
}

.pause-btn {
  justify-self: end;
  width: 150px;
  white-space: pre;
}

@media (max-width: 760px) {
  .matrix-area {
    padding: 0;
  }

  .now-playing {
    grid-template-columns: 1fr;
    justify-items: stretch;
  }

  .nav {
    justify-content: space-between;
  }

  .nav-btn {
    flex: 1;
    width: auto;
  }

  .pause-btn {
    justify-self: stretch;
    width: auto;
  }
}
</style>

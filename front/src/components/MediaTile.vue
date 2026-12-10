<script setup lang="ts">
import { api } from '@/api/client'
import { isVideo } from '@/format'
import type { Media } from '@/types'

defineProps<{ media: Media; active: boolean; disabled?: boolean; size?: number }>()
defineEmits<{ select: [] }>()
</script>

<template>
  <figure class="tile" :style="{ '--size': `${size ?? 132}px` }" :data-active="active" data-testid="media-tile">
    <button
      type="button"
      class="thumb"
      :class="{ 'is-active': active }"
      :disabled="disabled"
      :aria-label="`Afficher ${media.name} sur le panneau`"
      :aria-pressed="active"
      @click="$emit('select')"
    >
      <img :src="api.thumbnailUrl(media.id)" alt="" draggable="false" />
      <span v-if="active" class="badge badge-live">À L'ÉCRAN</span>
      <span v-if="media.animated" class="badge badge-gif">{{ isVideo(media) ? 'MP4' : 'GIF' }}</span>
    </button>
    <figcaption class="name" :class="{ 'is-active': active }" :title="media.name">{{ media.name }}</figcaption>
    <slot />
  </figure>
</template>

<style scoped>
.tile {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  width: var(--size);
  margin: 0;
  flex: none;
}

.thumb {
  position: relative;
  display: grid;
  place-items: center;
  width: var(--size);
  height: var(--size);
  padding: 14px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--card);
  transition: border-color 0.15s;
}

.thumb:hover:not(:disabled) {
  border-color: var(--accent);
}

.thumb.is-active {
  border: 2.5px solid var(--accent);
  padding: 12.5px;
}

.thumb:disabled {
  cursor: default;
}

.thumb img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  border-radius: 3px;
  image-rendering: pixelated;
}

.badge {
  position: absolute;
  top: 8px;
  height: 18px;
  padding: 0 6px;
  border-radius: 5px;
  color: #fff;
  font-size: 9px;
  font-weight: 700;
  line-height: 18px;
}

.badge-gif {
  right: 8px;
  background: var(--badge-dark);
}

.badge-live {
  left: 8px;
  background: var(--accent);
}

.name {
  max-width: 100%;
  overflow: hidden;
  color: var(--muted);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.name.is-active {
  color: var(--text);
  font-weight: 700;
}
</style>

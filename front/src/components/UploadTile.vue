<script setup lang="ts">
import { computed, ref } from 'vue'
import { useAppStore } from '@/stores/app'

const props = withDefaults(defineProps<{ size?: number; wide?: boolean }>(), { size: 132, wide: false })

const store = useAppStore()
const input = ref<HTMLInputElement>()
const dragging = ref(false)

/** Même limite que le serveur (back/src/gallery.rs). */
const MAX_FILE_SIZE = 400 * 1024 * 1024
const ACCEPT = 'image/png,image/jpeg,image/gif,image/webp,application/zip,.zip,video/mp4,.mp4'

/** « Import… 42 % » pendant l'envoi, puis « Conversion… » côté serveur. */
const status = computed(() => {
  if (!store.uploading) return 'Importer'
  const ratio = store.uploadProgress ?? 0
  return ratio < 1 ? `Import… ${Math.round(ratio * 100)} %` : 'Conversion…'
})

function send(list: FileList | null | undefined) {
  if (!list?.length) return
  const files = Array.from(list)
  const tooBig = files.filter((f) => f.size > MAX_FILE_SIZE)
  if (tooBig.length) {
    store.error = `Fichier trop volumineux (400 Mo max) : ${tooBig.map((f) => f.name).join(', ')}`
    return
  }
  void store.upload(files)
}

function onChange(event: Event) {
  const target = event.target as HTMLInputElement
  send(target.files)
  target.value = ''
}

function onDrop(event: DragEvent) {
  dragging.value = false
  send(event.dataTransfer?.files)
}
</script>

<template>
  <button
    type="button"
    class="upload"
    :class="{ dragging, wide: props.wide }"
    :style="{ '--size': `${props.size}px` }"
    :disabled="store.uploading"
    data-testid="upload-tile"
    @click="input?.click()"
    @dragover.prevent="dragging = true"
    @dragleave="dragging = false"
    @drop.prevent="onDrop"
  >
    <span class="plus" aria-hidden="true">+</span>
    <span class="title" data-testid="upload-status">{{ status }}</span>
    <span class="hint">{{ props.wide ? 'PNG · JPEG · GIF · WebP · ZIP · MP4 — 400 Mo max' : 'ou glisser-déposer' }}</span>
    <input
      ref="input"
      class="visually-hidden"
      type="file"
      multiple
      :accept="ACCEPT"
      tabindex="-1"
      data-testid="upload-input"
      @change="onChange"
      @click.stop
    />
  </button>
</template>

<style scoped>
.upload {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  width: var(--size);
  height: var(--size);
  flex: none;
  border: 1.5px solid var(--accent);
  border-radius: 12px;
  background: var(--accent-tint);
  color: var(--accent);
  transition: background-color 0.15s;
}

.upload.wide {
  width: 100%;
  height: 120px;
  border-style: dashed;
}

.upload:hover:not(:disabled),
.upload.dragging {
  background: var(--accent-soft);
}

.plus {
  font-size: 34px;
  font-weight: 700;
  line-height: 1;
}

.title {
  margin-top: 8px;
  font-size: 13px;
  font-weight: 700;
}

.hint {
  margin-top: 4px;
  color: var(--muted);
  font-size: 10px;
}

.upload.wide .hint {
  font-size: 11px;
}
</style>

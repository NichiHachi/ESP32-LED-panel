<script setup lang="ts">
import { computed, ref } from 'vue'
import MediaTile from '@/components/MediaTile.vue'
import UploadTile from '@/components/UploadTile.vue'
import { useAppStore } from '@/stores/app'

const store = useAppStore()
const sort = ref<'gallery' | 'name' | 'recent'>('gallery')

const items = computed(() => {
  const list = [...store.media]
  if (sort.value === 'name') list.sort((a, b) => a.name.localeCompare(b.name, 'fr'))
  if (sort.value === 'recent') list.sort((a, b) => Date.parse(b.created_at) - Date.parse(a.created_at))
  return list
})

function rename(id: string, current: string) {
  const name = window.prompt('Nouveau nom', current)?.trim()
  if (name && name !== current) void store.renameMedia(id, name)
}

function remove(id: string, name: string) {
  if (window.confirm(`Supprimer « ${name} » de la galerie ?`)) void store.deleteMedia(id)
}
</script>

<template>
  <section class="card gallery-page" data-testid="gallery-page" aria-labelledby="gallery-page-title">
    <div class="card-head">
      <h2 id="gallery-page-title" class="card-title">Galerie</h2>
      <label class="sort">
        <span class="card-meta">Trier par</span>
        <select v-model="sort" class="select" data-testid="gallery-sort">
          <option value="gallery">Ordre de lecture</option>
          <option value="name">Nom</option>
          <option value="recent">Plus récents</option>
        </select>
      </label>
    </div>

    <UploadTile wide />

    <p v-if="items.length === 0" class="empty">La galerie est vide : importez une première image.</p>
    <div v-else class="grid">
      <MediaTile
        v-for="item in items"
        :key="item.id"
        :media="item"
        :size="168"
        :active="item.id === store.display?.current_media"
        :disabled="!store.displayOnline"
        @select="store.play(item.id)"
      >
        <div class="tile-actions">
          <button type="button" class="link-btn" data-testid="btn-rename-media" @click="rename(item.id, item.name)">
            Renommer
          </button>
          <button type="button" class="link-btn danger" data-testid="btn-delete-media" @click="remove(item.id, item.name)">
            Supprimer
          </button>
        </div>
      </MediaTile>
    </div>
  </section>
</template>

<style scoped>
.sort {
  display: flex;
  align-items: center;
  gap: 10px;
}

.select {
  height: 34px;
  padding: 0 10px;
  border: 1px solid var(--line);
  border-radius: var(--radius-control);
  background: var(--card);
  font-size: 13px;
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
  justify-items: center;
  gap: 24px 16px;
  margin-top: 24px;
}

.tile-actions {
  display: flex;
  gap: 14px;
}

.danger {
  color: var(--danger);
}

.empty {
  margin: 24px 0 0;
  color: var(--muted);
}

@media (max-width: 640px) {
  .grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .grid :deep(.tile),
  .grid :deep(.thumb) {
    width: 100%;
  }

  .grid :deep(.thumb) {
    height: auto;
    aspect-ratio: 1;
  }
}
</style>

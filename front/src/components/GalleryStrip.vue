<script setup lang="ts">
import MediaTile from './MediaTile.vue'
import UploadTile from './UploadTile.vue'
import { useAppStore } from '@/stores/app'

const store = useAppStore()
</script>

<template>
  <section class="card gallery-card" data-testid="gallery-strip" aria-labelledby="gallery-title">
    <div class="card-head">
      <div class="title-group">
        <h2 id="gallery-title" class="card-title">Galerie</h2>
        <RouterLink to="/galerie" class="link-btn">Tout voir →</RouterLink>
      </div>
      <span class="card-meta">
        {{ store.media.length }} média{{ store.media.length > 1 ? 's' : '' }} stocké{{
          store.media.length > 1 ? 's' : ''
        }}
        sur le serveur
      </span>
    </div>
    <div class="strip" data-scroll-x>
      <UploadTile />
      <MediaTile
        v-for="item in store.media"
        :key="item.id"
        :media="item"
        :active="item.id === store.display?.current_media"
        :disabled="!store.displayOnline"
        @select="store.play(item.id)"
      />
    </div>
  </section>
</template>

<style scoped>
.gallery-card {
  padding-bottom: 16px;
}

.title-group {
  display: flex;
  align-items: baseline;
  gap: 28px;
}

.gallery-card .card-head {
  flex-wrap: wrap;
}

@media (max-width: 640px) {
  .gallery-card .card-meta {
    width: 100%;
    text-align: left;
  }
}

.strip {
  display: flex;
  gap: 16px;
  overflow-x: auto;
  padding-bottom: 6px;
  scrollbar-width: thin;
}
</style>

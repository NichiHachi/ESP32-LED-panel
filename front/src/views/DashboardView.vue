<script setup lang="ts">
import GalleryStrip from '@/components/GalleryStrip.vue'
import PanelCard from '@/components/PanelCard.vue'
import SettingsCard from '@/components/SettingsCard.vue'
</script>

<template>
  <div class="dashboard">
    <PanelCard />
    <SettingsCard />
    <GalleryStrip class="span-all" />
  </div>
</template>

<style scoped>
.dashboard {
  display: grid;
  grid-template-columns: minmax(0, 860fr) minmax(0, 532fr);
  gap: var(--gap);
  align-items: stretch;
}

.span-all {
  grid-column: 1 / -1;
}

@media (max-width: 1100px) {
  .dashboard {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (max-width: 640px) {
  .dashboard {
    gap: 16px;
  }
}
</style>

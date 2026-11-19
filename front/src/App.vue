<script setup lang="ts">
import { onMounted } from 'vue'
import AppHeader from '@/components/AppHeader.vue'
import { useAppStore } from '@/stores/app'

const store = useAppStore()
onMounted(() => store.init())
</script>

<template>
  <AppHeader />
  <div v-if="store.loaded && !store.serverReachable" class="banner banner-error" role="alert" data-testid="server-banner">
    Impossible de joindre le serveur. Vérifiez que <code>esp-led-manager</code> tourne sur le PC (port 18080). Nouvelle
    tentative automatique…
  </div>
  <div v-else-if="store.error" class="banner banner-error" role="alert" data-testid="error-banner">
    {{ store.error }}
    <button type="button" class="banner-close" aria-label="Fermer" @click="store.error = null">×</button>
  </div>
  <main class="page">
    <RouterView />
  </main>
</template>

<style scoped>
.page {
  padding: var(--gutter);
  max-width: 1440px;
  margin: 0 auto;
}

.banner {
  display: flex;
  align-items: center;
  gap: 12px;
  margin: var(--gutter) var(--gutter) 0;
  padding: 12px 16px;
  border-radius: 10px;
  font-size: 13px;
}

.banner-error {
  background: #fdecec;
  color: #8a2222;
  border: 1px solid #f3c4c4;
}

.banner code {
  font-family: Consolas, monospace;
}

.banner-close {
  margin-left: auto;
  border: 0;
  background: none;
  font-size: 18px;
  line-height: 1;
  color: inherit;
}

@media (max-width: 640px) {
  .page {
    padding: 16px;
  }

  .banner {
    margin: 16px 16px 0;
  }
}
</style>

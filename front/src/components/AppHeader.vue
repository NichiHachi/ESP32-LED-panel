<script setup lang="ts">
import LogoMark from './LogoMark.vue'
import StatusPill from './StatusPill.vue'
import { useAppStore } from '@/stores/app'

const store = useAppStore()

const tabs = [
  { to: '/', label: 'Tableau de bord' },
  { to: '/galerie', label: 'Galerie' },
  { to: '/objets', label: 'Objets' },
]
</script>

<template>
  <header class="header">
    <RouterLink to="/" class="brand">
      <LogoMark />
      <span class="brand-name">LED Panel</span>
    </RouterLink>
    <nav class="tabs" aria-label="Navigation principale">
      <RouterLink v-for="tab in tabs" :key="tab.to" :to="tab.to" class="tab" exact-active-class="is-active">
        {{ tab.label }}
      </RouterLink>
    </nav>
    <div class="status" data-testid="header-status">
      <StatusPill
        :online="store.displayOnline"
        :label="store.displayOnline ? 'Panneau en ligne' : 'Panneau hors ligne'"
        short="Panneau"
        data-testid="pill-display"
      />
      <StatusPill
        :online="store.remoteOnline"
        :label="store.remoteOnline ? 'Télécommande en ligne' : 'Télécommande hors ligne'"
        short="Télécommande"
        data-testid="pill-remote"
      />
    </div>
  </header>
</template>

<style scoped>
.header {
  display: flex;
  align-items: center;
  gap: 16px;
  height: 64px;
  padding: 0 28px;
  background: var(--card);
  border-bottom: 1px solid var(--line);
}

.brand {
  display: flex;
  align-items: center;
  gap: 12px;
  color: var(--text);
  text-decoration: none;
  flex: none;
}

.brand-name {
  font-size: 18px;
  font-weight: 700;
}

.tabs {
  display: flex;
  gap: 8px;
  margin-left: 152px;
}

.tab {
  display: inline-flex;
  align-items: center;
  height: 34px;
  padding: 0 16px;
  border-radius: var(--radius-control);
  color: var(--muted);
  font-size: 14px;
  text-decoration: none;
  white-space: nowrap;
}

.tab:hover {
  color: var(--accent);
}

.tab.is-active {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 700;
}

.status {
  display: flex;
  gap: 10px;
  margin-left: auto;
}

@media (max-width: 1100px) {
  .tabs {
    margin-left: 24px;
  }
}

@media (max-width: 860px) {
  .header {
    flex-wrap: wrap;
    height: auto;
    padding: 12px 16px 0;
    row-gap: 10px;
  }

  .tabs {
    order: 3;
    width: calc(100% + 32px);
    margin: 0 -16px;
    padding: 0 16px 10px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .tab {
    flex: 1 0 auto;
    justify-content: center;
  }
}
</style>

<script setup lang="ts">
import { useRouter } from 'vue-router'
import LogoMark from './LogoMark.vue'
import StatusPill from './StatusPill.vue'
import { useAppStore } from '@/stores/app'
import { useAuthStore } from '@/stores/auth'

const store = useAppStore()
const auth = useAuthStore()
const router = useRouter()

// `short` : libellé affiché sur mobile, où les 4 onglets doivent tenir sur une ligne.
const tabs = [
  { to: '/', label: 'Tableau de bord', short: 'Accueil' },
  { to: '/galerie', label: 'Galerie', short: 'Galerie' },
  { to: '/objets', label: 'Objets', short: 'Objets' },
  { to: '/utilisateurs', label: 'Utilisateurs', short: 'Comptes' },
]

async function logout() {
  await auth.logout()
  store.reset()
  await router.push({ name: 'login' })
}
</script>

<template>
  <header class="header">
    <RouterLink to="/" class="brand">
      <LogoMark />
      <span class="brand-name">LED Panel</span>
    </RouterLink>
    <nav class="tabs" aria-label="Navigation principale">
      <RouterLink
        v-for="tab in tabs"
        :key="tab.to"
        :to="tab.to"
        class="tab"
        exact-active-class="is-active"
        :aria-label="tab.label"
      >
        <span class="tab-label">{{ tab.label }}</span>
        <span class="tab-short" aria-hidden="true">{{ tab.short }}</span>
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
    <div class="account" data-testid="account">
      <span class="avatar" aria-hidden="true">{{ auth.user?.username.charAt(0).toUpperCase() }}</span>
      <span class="username" data-testid="current-user">{{ auth.user?.username }}</span>
      <button type="button" class="link-btn" data-testid="btn-logout" @click="logout">Déconnexion</button>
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
  margin-left: 48px;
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

.account {
  display: flex;
  align-items: center;
  gap: 8px;
  padding-left: 14px;
  border-left: 1px solid var(--line);
  flex: none;
}

.avatar {
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  border-radius: 50%;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12px;
  font-weight: 700;
}

.username {
  font-size: 13px;
  font-weight: 700;
  max-width: 120px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tab-short {
  display: none;
}

/* Sous 1280 px, 4 onglets + état + compte ne tiennent plus sur une ligne :
   les onglets passent sur une deuxième ligne. */
@media (max-width: 1280px) {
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

@media (max-width: 640px) {
  .tab {
    padding: 0 10px;
    font-size: 13px;
  }

  .tab-label {
    display: none;
  }

  .tab-short {
    display: inline;
  }

  .username {
    display: none;
  }

  .account {
    padding-left: 0;
    border-left: 0;
  }
}
</style>

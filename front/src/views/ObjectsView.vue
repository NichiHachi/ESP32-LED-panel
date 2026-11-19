<script setup lang="ts">
import { computed } from 'vue'
import ActivityLog from '@/components/ActivityLog.vue'
import DeviceCard from '@/components/DeviceCard.vue'
import RemoteCommands from '@/components/RemoteCommands.vue'
import { useAppStore } from '@/stores/app'
import { ACTION_LABELS, formatAgo, formatDuration, useNow } from '@/format'

const store = useAppStore()
const now = useNow(1000)

const dash = '—'

const displayRows = computed(() => {
  const d = store.display
  if (!d) return []
  return [
    { label: 'Identifiant', value: d.id },
    { label: 'Adresse IP', value: d.ip ?? dash },
    { label: 'Firmware', value: `display ${d.firmware} (${d.profile})` },
    {
      label: 'Matrice',
      value:
        d.caps.chain_length > 1
          ? `${d.caps.width} × ${d.caps.height} (${d.caps.chain_length} dalles ${d.caps.width / d.caps.chain_length}×${d.caps.height} chaînées)`
          : `${d.caps.width} × ${d.caps.height}`,
    },
    { label: 'Driver / rafraîchissement', value: `${d.caps.driver} · ${d.caps.max_fps} Hz` },
    { label: 'Wi-Fi', value: d.rssi != null && d.online ? `${d.rssi} dBm` : dash },
    { label: 'Connecté depuis', value: d.online ? formatDuration(d.connected_since, now.value) : dash },
    { label: 'Média affiché', value: store.currentMedia?.name ?? dash },
  ]
})

const remoteRows = computed(() => {
  const r = store.remote
  if (!r) return []
  return [
    { label: 'Identifiant', value: r.id },
    { label: 'Adresse IP', value: r.ip ?? dash },
    { label: 'Firmware', value: `remote ${r.firmware}` },
    { label: 'Pilote', value: store.display?.name ?? dash },
  ]
})

const lastAction = computed(() => {
  const r = store.remote
  if (!r?.last_action) return null
  return `Dernière action : « ${ACTION_LABELS[r.last_action]} » ${formatAgo(r.last_action_at, now.value)}`
})

function rename(kind: 'display' | 'remote') {
  const current = kind === 'display' ? store.display?.name : store.remote?.name
  const name = window.prompt('Nouveau nom', current ?? '')?.trim()
  if (name && name !== current) void store.renameDevice(kind, name)
}

function restart() {
  if (window.confirm('Redémarrer le panneau ? L’affichage sera coupé quelques secondes.')) void store.restart()
}
</script>

<template>
  <div class="objects">
    <DeviceCard
      v-if="store.display"
      kind="display"
      :title="store.display.name"
      subtitle="Afficheur · ESP32-S3-DevKitC-1"
      :online="store.displayOnline"
      :rows="displayRows"
    >
      <template #actions>
        <button
          type="button"
          class="btn btn-primary"
          :disabled="!store.displayOnline"
          data-testid="btn-identify"
          @click="store.identify()"
        >
          ✦&nbsp; Identifier
        </button>
        <button type="button" class="btn btn-outline btn-wide" data-testid="btn-rename-display" @click="rename('display')">
          Renommer
        </button>
        <button
          type="button"
          class="btn btn-outline btn-wider"
          :disabled="!store.displayOnline"
          data-testid="btn-restart"
          @click="restart"
        >
          Redémarrer
        </button>
      </template>
    </DeviceCard>
    <section v-else class="card placeholder" data-testid="device-display-missing">
      <h2 class="card-title">Panneau LED</h2>
      <p>Le panneau ne s'est encore jamais connecté au serveur.</p>
    </section>

    <DeviceCard
      v-if="store.remote"
      kind="remote"
      :title="store.remote.name"
      :subtitle="`ESP32-DevKitC · ${store.remote.button_count} boutons${store.remote.has_potentiometer ? ' + potentiomètre' : ''}`"
      :online="store.remoteOnline"
      :rows="remoteRows"
    >
      <div class="remote-extra">
        <h3 class="subhead">Commandes</h3>
        <RemoteCommands :last-action="store.remote.last_action" :brightness="store.display?.brightness ?? 0" />
        <p class="last-action" data-testid="last-action">{{ lastAction ?? 'Aucune action reçue' }}</p>
      </div>
      <template #actions>
        <button
          type="button"
          class="btn btn-outline btn-test"
          :class="{ 'is-active': store.remote.test_mode }"
          :aria-pressed="store.remote.test_mode"
          :disabled="!store.remoteOnline"
          data-testid="btn-test-mode"
          @click="store.setRemoteTestMode(!store.remote.test_mode)"
        >
          {{ store.remote.test_mode ? 'Arrêter le test' : 'Tester les boutons' }}
        </button>
      </template>
    </DeviceCard>
    <section v-else class="card placeholder" data-testid="device-remote-missing">
      <h2 class="card-title">Télécommande</h2>
      <p>La télécommande ne s'est encore jamais connectée au serveur.</p>
    </section>

    <ActivityLog class="span-all" :entries="store.journal" />
  </div>
</template>

<style scoped>
.objects {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--gap);
}

.span-all {
  grid-column: 1 / -1;
}

.btn-primary {
  width: 150px;
}

.btn-wide {
  width: 130px;
}

.btn-wider {
  width: 170px;
}

.btn-test {
  width: 170px;
}

.remote-extra {
  margin-top: 22px;
}

.subhead {
  margin: 0 0 12px;
  font-size: 13px;
  font-weight: 700;
}

.last-action {
  margin: 12px 0 0;
  color: var(--accent);
  font-size: 12px;
  font-weight: 700;
}

.placeholder p {
  color: var(--muted);
}

@media (max-width: 1000px) {
  .objects {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (max-width: 640px) {
  .objects {
    gap: 16px;
  }

  .btn-primary,
  .btn-wide,
  .btn-wider,
  .btn-test {
    width: auto;
  }
}
</style>

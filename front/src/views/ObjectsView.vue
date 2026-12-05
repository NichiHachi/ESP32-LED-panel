<script setup lang="ts">
import { computed } from 'vue'
import ActivityLog from '@/components/ActivityLog.vue'
import DeviceCard from '@/components/DeviceCard.vue'
import RemoteCommands from '@/components/RemoteCommands.vue'
import { useAppStore } from '@/stores/app'
import { ACTION_LABELS, formatAgo, formatLastSeen, useNow } from '@/format'

const store = useAppStore()
const now = useNow(1000)

const dash = '—'

const displayRows = computed(() => {
  const d = store.display
  if (!d) return []
  const { width, height, chain_length, driver, max_fps } = d.caps
  return [
    { label: 'Identifiant', value: d.id },
    { label: 'Firmware', value: `display ${d.firmware}` },
    {
      label: 'Matrice',
      value:
        chain_length > 1
          ? `${width} × ${height} (${chain_length} dalles ${width / chain_length}×${height} chaînées)`
          : `${width} × ${height}`,
    },
    { label: 'Driver / rafraîchissement', value: `${driver} · ${max_fps} Hz` },
    { label: 'Luminosité matérielle', value: `${d.hw_brightness} / 63` },
    { label: d.online ? 'Connecté depuis' : 'Vu pour la dernière fois', value: formatLastSeen(d.last_seen, d.online, now.value) },
    { label: 'Média affiché', value: store.currentMedia?.name ?? dash },
  ]
})

const remoteRows = computed(() => {
  const r = store.remote
  if (!r) return []
  return [
    { label: 'Identifiant', value: r.id },
    { label: 'Firmware', value: `remote ${r.firmware}` },
    { label: 'Pilote', value: store.display?.name ?? dash },
    { label: r.online ? 'Connectée depuis' : 'Vue pour la dernière fois', value: formatLastSeen(r.last_seen, r.online, now.value) },
  ]
})

const lastAction = computed(() => {
  const action = store.remote?.last_action
  if (!action) return null
  const at = store.lastRemoteEvent?.action === action ? store.lastRemoteEvent.at : null
  const ago = at ? ` ${formatAgo(at, now.value)}` : ''
  return `Dernière action : « ${ACTION_LABELS[action]} »${ago}`
})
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
    />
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
        <RemoteCommands :last-action="store.remote.last_action" :brightness="store.brightness" />
        <p class="last-action" data-testid="last-action">{{ lastAction ?? 'Aucune action reçue' }}</p>
      </div>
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
}
</style>

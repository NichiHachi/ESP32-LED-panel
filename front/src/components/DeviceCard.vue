<script setup lang="ts">
import StatusPill from './StatusPill.vue'

defineProps<{
  kind: 'display' | 'remote'
  title: string
  subtitle: string
  online: boolean
  rows: { label: string; value: string }[]
}>()
</script>

<template>
  <section class="card device-card" :data-testid="`device-${kind}`">
    <header class="device-head">
      <span class="icon" :class="kind" aria-hidden="true">
        <template v-if="kind === 'display'">
          <span v-for="i in 28" :key="i" :class="{ light: (i + Math.floor((i - 1) / 7)) % 2 === 1 }" />
        </template>
        <span v-else class="remote-body"><i /><i /><i /></span>
      </span>
      <div class="titles">
        <h2 class="device-title">{{ title }}</h2>
        <p class="device-subtitle">{{ subtitle }}</p>
      </div>
      <StatusPill :online="online" :label="online ? 'En ligne' : 'Hors ligne'" class="device-pill" />
    </header>

    <dl class="info">
      <div v-for="row in rows" :key="row.label" class="info-row">
        <dt>{{ row.label }}</dt>
        <dd>{{ row.value }}</dd>
      </div>
    </dl>

    <slot />

    <div v-if="$slots.actions" class="actions">
      <slot name="actions" />
    </div>
  </section>
</template>

<style scoped>
.device-card {
  display: flex;
  flex-direction: column;
}

.device-head {
  display: flex;
  align-items: center;
  gap: 16px;
}

.icon {
  display: grid;
  place-content: center;
  width: 56px;
  height: 56px;
  border-radius: 12px;
  flex: none;
}

.icon.display {
  grid-template-columns: repeat(7, 5px);
  gap: 1.6px;
  background: var(--accent-soft);
}

.icon.display span {
  width: 5px;
  height: 5px;
  border-radius: 1px;
  background: var(--accent);
}

.icon.display span.light {
  background: #a79ef0;
}

.icon.remote {
  background: var(--ok-soft);
}

.remote-body {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  width: 16px;
  height: 40px;
  border-radius: 5px;
  background: var(--ok);
}

.remote-body i {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: #fff;
}

.titles {
  min-width: 0;
  flex: 1;
}

.device-title {
  margin: 0;
  font-size: 18px;
  font-weight: 700;
}

.device-subtitle {
  margin: 2px 0 0;
  color: var(--muted);
  font-size: 12px;
}

.device-pill {
  align-self: flex-start;
  margin-top: 8px;
}

.info {
  margin: 30px 0 0;
}

.info-row {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  padding: 6px 0 5px;
  border-bottom: 1px solid var(--line);
  font-size: 13px;
}

.info-row:last-child {
  border-bottom: 0;
}

.info dt {
  color: var(--muted);
}

.info dd {
  margin: 0;
  font-weight: 700;
  text-align: right;
  overflow-wrap: anywhere;
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 14px;
  margin-top: auto;
  padding-top: 24px;
}

@media (max-width: 640px) {
  .device-head {
    flex-wrap: wrap;
  }

  .actions :deep(.btn) {
    flex: 1 1 auto;
  }
}
</style>

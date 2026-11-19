<script setup lang="ts">
defineProps<{ online: boolean; label: string; short?: string }>()
</script>

<template>
  <span class="pill" :class="online ? 'is-online' : 'is-offline'" :data-online="online">
    <span class="dot" aria-hidden="true" />
    <span class="label">{{ label }}</span>
    <span v-if="short" class="label-short" aria-hidden="true">{{ short }}</span>
  </span>
</template>

<style scoped>
.pill {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  height: 28px;
  padding: 0 14px 0 10px;
  border-radius: 14px;
  font-size: 12px;
  font-weight: 700;
  white-space: nowrap;
  flex: none;
}

.dot {
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: currentColor;
}

.is-online {
  background: var(--ok-soft);
  color: var(--ok);
}

.is-offline {
  background: var(--off-soft);
  color: var(--muted);
}

.is-offline .dot {
  background: var(--off);
}

.label-short {
  display: none;
}

@media (max-width: 640px) {
  .pill:has(.label-short) .label {
    display: none;
  }

  .label-short {
    display: inline;
  }
}
</style>

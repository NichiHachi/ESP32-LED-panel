<script setup lang="ts" generic="T extends string | number">
defineProps<{
  options: { value: T; label: string }[]
  label: string
  disabled?: boolean
  size?: 'md' | 'sm'
}>()
const model = defineModel<T>({ required: true })
</script>

<template>
  <div class="segmented" :class="`size-${size ?? 'md'}`" role="radiogroup" :aria-label="label">
    <button
      v-for="option in options"
      :key="option.value"
      type="button"
      role="radio"
      class="segment"
      :class="{ 'is-active': option.value === model }"
      :aria-checked="option.value === model"
      :disabled="disabled"
      @click="model = option.value"
    >
      {{ option.label }}
    </button>
  </div>
</template>

<style scoped>
.segmented {
  display: flex;
  height: 34px;
  padding: 3px;
  border-radius: var(--radius-control);
  background: var(--segment-bg);
}

.size-sm {
  height: 30px;
}

.segment {
  flex: 1 1 0;
  min-width: 0;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font-size: 12px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  padding: 0 6px;
}

.segment:hover:not(:disabled):not(.is-active) {
  color: var(--text);
}

.segment.is-active {
  background: var(--card);
  border-color: var(--line);
  color: var(--accent);
  font-weight: 700;
}

.segment:disabled {
  opacity: 0.55;
}
</style>

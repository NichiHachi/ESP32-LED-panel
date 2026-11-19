<script setup lang="ts">
defineProps<{ label: string; disabled?: boolean }>()
const model = defineModel<boolean>({ required: true })
</script>

<template>
  <label class="toggle-row">
    <span>{{ label }}</span>
    <button
      type="button"
      role="switch"
      class="switch"
      :class="{ on: model }"
      :aria-checked="model"
      :aria-label="label"
      :disabled="disabled"
      @click="model = !model"
    >
      <span class="knob" />
    </button>
  </label>
</template>

<style scoped>
.toggle-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  min-height: 36px;
  font-size: 13px;
}

.switch {
  position: relative;
  width: 42px;
  height: 24px;
  border: 0;
  border-radius: 12px;
  background: var(--switch-off);
  padding: 0;
  flex: none;
  transition: background-color 0.15s;
}

.switch.on {
  background: var(--accent);
}

.knob {
  position: absolute;
  top: 3px;
  left: 3px;
  width: 18px;
  height: 18px;
  border-radius: 50%;
  background: #fff;
  transition: transform 0.15s;
}

.switch.on .knob {
  transform: translateX(18px);
}

.switch:disabled {
  opacity: 0.5;
}
</style>

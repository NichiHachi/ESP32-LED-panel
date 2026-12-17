<template>
  <span class="logo" aria-hidden="true">
    <span v-for="i in 9" :key="i" :class="{ light: i % 2 === 0 }" />
  </span>
</template>

<style scoped>
.logo {
  display: grid;
  grid-template-columns: repeat(3, 5.5px);
  gap: 2px;
  place-content: center;
  width: 32px;
  height: 32px;
  border-radius: 8px;
  background: var(--accent);
  flex: none;
}

.logo span {
  width: 5.5px;
  height: 5.5px;
  border-radius: 1px;
  background: #fff;
}

.logo span.light {
  background: #a79ef0;
}
</style>

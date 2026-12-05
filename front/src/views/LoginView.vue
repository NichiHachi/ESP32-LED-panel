<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import LogoMark from '@/components/LogoMark.vue'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const router = useRouter()
const route = useRoute()

const username = ref('')
const password = ref('')
const confirm = ref('')
const error = ref<string | null>(null)
const busy = ref(false)

/** Aucun compte encore : on crée le premier. */
const firstAccount = computed(() => !auth.hasUsers)

async function submit() {
  error.value = null
  if (firstAccount.value && password.value !== confirm.value) {
    error.value = 'Les deux mots de passe ne correspondent pas.'
    return
  }
  busy.value = true
  try {
    if (firstAccount.value) await auth.setup(username.value.trim(), password.value)
    else await auth.login(username.value.trim(), password.value)
    const redirect = typeof route.query.redirect === 'string' ? route.query.redirect : '/'
    await router.replace(redirect.startsWith('/') ? redirect : '/')
  } catch (e) {
    error.value = e instanceof Error ? e.message : 'Connexion impossible.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="login-page">
    <form class="card login-card" data-testid="login-form" @submit.prevent="submit">
      <div class="brand">
        <LogoMark />
        <span class="brand-name">LED Panel</span>
      </div>

      <h1 class="title">{{ firstAccount ? 'Créer le premier compte' : 'Connexion' }}</h1>
      <p class="subtitle">
        {{
          firstAccount
            ? 'Aucun compte n’existe encore : ce compte pourra ensuite en créer d’autres.'
            : 'Connectez-vous pour piloter le panneau.'
        }}
      </p>

      <label class="field">
        <span class="field-label">Nom d'utilisateur</span>
        <input
          v-model="username"
          class="input"
          name="username"
          autocomplete="username"
          autocapitalize="none"
          required
          data-testid="login-username"
        />
      </label>
      <label class="field">
        <span class="field-label">Mot de passe</span>
        <input
          v-model="password"
          class="input"
          type="password"
          name="password"
          :autocomplete="firstAccount ? 'new-password' : 'current-password'"
          required
          data-testid="login-password"
        />
      </label>
      <label v-if="firstAccount" class="field">
        <span class="field-label">Confirmer le mot de passe</span>
        <input
          v-model="confirm"
          class="input"
          type="password"
          autocomplete="new-password"
          required
          data-testid="login-confirm"
        />
      </label>

      <p v-if="!auth.reachable" class="error" role="alert" data-testid="server-banner">
        Impossible de joindre le serveur. Vérifiez que <code>esp-led-manager</code> tourne sur le PC (port 18080).
      </p>
      <p v-if="error" class="error" role="alert" data-testid="login-error">{{ error }}</p>

      <button type="submit" class="btn btn-primary submit" :disabled="busy" data-testid="login-submit">
        {{ busy ? 'Connexion…' : firstAccount ? 'Créer le compte' : 'Se connecter' }}
      </button>
    </form>
  </div>
</template>

<style scoped>
.login-page {
  display: grid;
  place-items: center;
  min-height: 100vh;
  padding: 24px 16px;
}

.login-card {
  display: flex;
  flex-direction: column;
  gap: 16px;
  width: 100%;
  max-width: 400px;
  padding: 32px 28px;
}

.brand {
  display: flex;
  align-items: center;
  gap: 12px;
}

.brand-name {
  font-size: 18px;
  font-weight: 700;
}

.title {
  margin: 8px 0 0;
  font-size: 22px;
  font-weight: 700;
}

.subtitle {
  margin: -8px 0 4px;
  color: var(--muted);
  font-size: 13px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.input {
  height: 42px;
  padding: 0 12px;
  border: 1px solid var(--line);
  border-radius: var(--radius-control);
  background: var(--card);
  font-size: 14px;
}

.input:focus {
  border-color: var(--accent);
  outline: none;
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.error {
  margin: 0;
  padding: 10px 12px;
  border-radius: 8px;
  background: #fdecec;
  color: #8a2222;
  font-size: 13px;
}

.submit {
  margin-top: 4px;
  width: 100%;
}
</style>

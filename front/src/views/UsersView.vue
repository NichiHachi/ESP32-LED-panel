<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { api } from '@/api/client'
import { useAuthStore } from '@/stores/auth'
import type { AuthUser } from '@/types'

const auth = useAuthStore()
const users = ref<AuthUser[]>([])
const username = ref('')
const password = ref('')
const error = ref<string | null>(null)
const notice = ref<string | null>(null)
const busy = ref(false)

const message = (e: unknown) => (e instanceof Error ? e.message : String(e))

async function load() {
  try {
    users.value = await api.users()
  } catch (e) {
    error.value = message(e)
  }
}

async function add() {
  error.value = null
  notice.value = null
  busy.value = true
  try {
    const created = await api.createUser(username.value.trim(), password.value)
    notice.value = `Compte « ${created.username} » créé.`
    username.value = ''
    password.value = ''
    await load()
  } catch (e) {
    error.value = message(e)
  } finally {
    busy.value = false
  }
}

async function remove(user: AuthUser) {
  if (!window.confirm(`Supprimer le compte « ${user.username} » ? Ses sessions seront fermées.`)) return
  error.value = null
  notice.value = null
  try {
    await api.deleteUser(user.username)
    await load()
  } catch (e) {
    error.value = message(e)
  }
}

const isMe = (user: AuthUser) => user.username.toLowerCase() === auth.user?.username.toLowerCase()
const created = (iso: string) => new Date(iso).toLocaleDateString('fr-FR', { dateStyle: 'medium' })

onMounted(load)
</script>

<template>
  <div class="users">
    <section class="card" data-testid="users-list" aria-labelledby="users-title">
      <div class="card-head">
        <h2 id="users-title" class="card-title">Utilisateurs</h2>
        <span class="card-meta">{{ users.length }} compte{{ users.length > 1 ? 's' : '' }}</span>
      </div>
      <ul class="list">
        <li v-for="user in users" :key="user.username" class="row" data-testid="user-row">
          <span class="avatar" aria-hidden="true">{{ user.username.charAt(0).toUpperCase() }}</span>
          <div class="who">
            <span class="name">
              {{ user.username }}
              <span v-if="isMe(user)" class="me">vous</span>
            </span>
            <span class="since">Créé le {{ created(user.created_at) }}</span>
          </div>
          <button
            type="button"
            class="link-btn danger"
            :disabled="isMe(user)"
            :title="isMe(user) ? 'Vous ne pouvez pas supprimer votre propre compte' : undefined"
            data-testid="btn-delete-user"
            @click="remove(user)"
          >
            Supprimer
          </button>
        </li>
      </ul>
    </section>

    <section class="card" aria-labelledby="add-title">
      <div class="card-head">
        <h2 id="add-title" class="card-title">Ajouter un compte</h2>
      </div>
      <form class="add" data-testid="add-user-form" @submit.prevent="add">
        <label class="field">
          <span class="field-label">Nom d'utilisateur</span>
          <input
            v-model="username"
            class="input"
            autocomplete="off"
            autocapitalize="none"
            required
            data-testid="new-username"
          />
        </label>
        <label class="field">
          <span class="field-label">Mot de passe</span>
          <input
            v-model="password"
            class="input"
            type="password"
            autocomplete="new-password"
            required
            data-testid="new-password"
          />
        </label>
        <p class="hint">3 à 32 caractères (lettres, chiffres, « _ - . ») ; mot de passe de 6 caractères minimum.</p>
        <p v-if="error" class="error" role="alert" data-testid="users-error">{{ error }}</p>
        <p v-if="notice" class="notice" role="status" data-testid="users-notice">{{ notice }}</p>
        <button type="submit" class="btn btn-primary" :disabled="busy" data-testid="btn-add-user">Créer le compte</button>
      </form>
    </section>
  </div>
</template>

<style scoped>
.users {
  display: grid;
  grid-template-columns: minmax(0, 860fr) minmax(0, 532fr);
  gap: var(--gap);
  align-items: start;
}

.list {
  margin: 0;
  padding: 0;
  list-style: none;
}

.row {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 12px 0;
  border-bottom: 1px solid var(--line);
}

.row:last-child {
  border-bottom: 0;
}

.avatar {
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  border-radius: 50%;
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 700;
  flex: none;
}

.who {
  display: flex;
  flex-direction: column;
  min-width: 0;
  flex: 1;
}

.name {
  font-size: 14px;
  font-weight: 700;
  overflow-wrap: anywhere;
}

.me {
  margin-left: 6px;
  padding: 1px 8px;
  border-radius: 10px;
  background: var(--ok-soft);
  color: var(--ok);
  font-size: 11px;
}

.since {
  color: var(--muted);
  font-size: 12px;
}

.danger {
  color: var(--danger);
}

.add {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.input {
  height: 40px;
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

.hint {
  margin: 0;
  color: var(--muted);
  font-size: 12px;
}

.error,
.notice {
  margin: 0;
  padding: 10px 12px;
  border-radius: 8px;
  font-size: 13px;
}

.error {
  background: #fdecec;
  color: #8a2222;
}

.notice {
  background: var(--ok-soft);
  color: var(--ok);
}

@media (max-width: 1000px) {
  .users {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>

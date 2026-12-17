import { defineStore } from 'pinia'
import { ref } from 'vue'
import { api, ApiError } from '@/api/client'
import type { AuthUser } from '@/types'

/** Utilisateur connecté. La session elle-même est un cookie HttpOnly. */
export const useAuthStore = defineStore('auth', () => {
  const user = ref<AuthUser | null>(null)
  /** Faux tant qu'aucun compte n'existe : l'écran propose alors d'en créer un. */
  const hasUsers = ref(true)
  const checked = ref(false)
  /** Faux si le serveur n'a pas répondu du tout (et non « refusé »). */
  const reachable = ref(true)
  let checking: Promise<void> | null = null

  /** Interroge le serveur une seule fois au démarrage. */
  function check(): Promise<void> {
    if (checked.value) return Promise.resolve()
    checking ??= (async () => {
      const [me, status] = await Promise.allSettled([api.me(), api.authStatus()])
      user.value = me.status === 'fulfilled' ? me.value : null
      if (status.status === 'fulfilled') hasUsers.value = status.value.has_users
      reachable.value = status.status === 'fulfilled' || status.reason instanceof ApiError
      checked.value = true
    })()
    return checking
  }

  async function login(username: string, password: string) {
    user.value = (await api.login(username, password)).user
    reachable.value = true
    hasUsers.value = true
  }

  /** Création du tout premier compte. */
  async function setup(username: string, password: string) {
    user.value = (await api.setup(username, password)).user
    hasUsers.value = true
  }

  async function logout() {
    try {
      await api.logout()
    } finally {
      user.value = null
    }
  }

  /** Session refusée par le serveur (expirée ou compte supprimé). */
  function expire() {
    user.value = null
  }

  return { user, hasUsers, checked, reachable, check, login, setup, logout, expire }
})

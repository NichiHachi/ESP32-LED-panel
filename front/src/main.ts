import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import { router } from './router'
import { setUnauthorizedHandler } from './api/client'
import { useAppStore } from './stores/app'
import { useAuthStore } from './stores/auth'
import './styles/main.css'

const app = createApp(App).use(createPinia()).use(router)

// Session expirée ou compte supprimé pendant l'utilisation : retour au login.
setUnauthorizedHandler(() => {
  useAuthStore().expire()
  useAppStore().reset()
  if (router.currentRoute.value.name !== 'login') void router.push({ name: 'login' })
})

app.mount('#app')

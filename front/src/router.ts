import { createRouter, createWebHistory } from 'vue-router'
import { useAuthStore } from './stores/auth'
import DashboardView from './views/DashboardView.vue'
import GalleryView from './views/GalleryView.vue'
import LoginView from './views/LoginView.vue'
import ObjectsView from './views/ObjectsView.vue'
import UsersView from './views/UsersView.vue'

declare module 'vue-router' {
  interface RouteMeta {
    title?: string
    /** Accessible sans être connecté. */
    public?: boolean
  }
}

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/connexion', name: 'login', component: LoginView, meta: { title: 'Connexion', public: true } },
    { path: '/', name: 'dashboard', component: DashboardView, meta: { title: 'Tableau de bord' } },
    { path: '/galerie', name: 'gallery', component: GalleryView, meta: { title: 'Galerie' } },
    { path: '/objets', name: 'objects', component: ObjectsView, meta: { title: 'Objets' } },
    { path: '/utilisateurs', name: 'users', component: UsersView, meta: { title: 'Utilisateurs' } },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

// Écran de login obligatoire : toute page protégée renvoie vers /connexion.
router.beforeEach(async (to) => {
  const auth = useAuthStore()
  await auth.check()
  if (to.meta.public) return auth.user ? '/' : true
  if (!auth.user) return { name: 'login', query: to.fullPath === '/' ? {} : { redirect: to.fullPath } }
  return true
})

router.afterEach((to) => {
  document.title = `${to.meta.title ?? ''} · LED Panel`
})

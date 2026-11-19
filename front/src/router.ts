import { createRouter, createWebHistory } from 'vue-router'
import DashboardView from './views/DashboardView.vue'
import GalleryView from './views/GalleryView.vue'
import ObjectsView from './views/ObjectsView.vue'

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', name: 'dashboard', component: DashboardView, meta: { title: 'Tableau de bord' } },
    { path: '/galerie', name: 'gallery', component: GalleryView, meta: { title: 'Galerie' } },
    { path: '/objets', name: 'objects', component: ObjectsView, meta: { title: 'Objets' } },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

router.afterEach((to) => {
  document.title = `${String(to.meta.title ?? '')} · LED Panel`
})

import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { api, appSocketUrl } from '@/api/client'
import {
  MAX_HW_BRIGHTNESS,
  type AppEvent,
  type ColorMode,
  type DisplayCommand,
  type DisplayState,
  type FitMode,
  type JournalEntry,
  type Media,
  type PlaybackClock,
  type RemoteState,
  type RenderOptions,
} from '@/types'

export const DEFAULT_OPTIONS: RenderOptions = {
  fit_mode: 'LETTERBOX',
  color_mode: 'RGB888',
  background_color: { r: 0, g: 0, b: 0 },
  contrast: 1,
  gamma: 1,
  rotation_deg: 0,
  flip_horizontal: false,
  flip_vertical: false,
}

export const COLOR_MODES: { value: ColorMode; label: string }[] = [
  { value: 'RGB888', label: 'RGB888' },
  { value: 'RGB565', label: 'RGB565' },
  { value: 'GRAYSCALE', label: 'Niveaux de gris' },
]

export const FIT_MODES: { value: FitMode; label: string }[] = [
  { value: 'LETTERBOX', label: 'Letterbox' },
  { value: 'CROP', label: 'Crop' },
  { value: 'STRETCH', label: 'Stretch' },
]

const JOURNAL_LIMIT = 200
const RECONNECT_MS = 2000

function debounce<A extends unknown[]>(fn: (...args: A) => void, ms: number) {
  let timer: ReturnType<typeof setTimeout> | undefined
  return (...args: A) => {
    clearTimeout(timer)
    timer = setTimeout(() => fn(...args), ms)
  }
}

export const useAppStore = defineStore('app', () => {
  const display = ref<DisplayState | null>(null)
  const remote = ref<RemoteState | null>(null)
  const media = ref<Media[]>([])
  /** Journal, du plus récent au plus ancien (rejoué par /ws/app à la connexion). */
  const journal = ref<JournalEntry[]>([])

  const serverReachable = ref(true)
  const loaded = ref(false)
  const error = ref<string | null>(null)
  const uploading = ref(false)
  /** Progression de l'envoi en cours (0..1), null hors envoi. */
  const uploadProgress = ref<number | null>(null)

  let socket: WebSocket | null = null
  let reconnectTimer: ReturnType<typeof setTimeout> | undefined
  /** Faux après déconnexion de l'utilisateur : plus de reconnexion du WebSocket. */
  let active = false

  // --- dérivés -------------------------------------------------------------
  const displayOnline = computed(() => !!display.value?.online)
  const remoteOnline = computed(() => !!remote.value?.online)
  /** Luminosité matérielle ramenée à 0..1. */
  const brightness = computed(() => (display.value?.hw_brightness ?? MAX_HW_BRIGHTNESS) / MAX_HW_BRIGHTNESS)
  const currentMedia = computed(() => media.value.find((m) => m.id === display.value?.current_media) ?? null)
  const galleryPosition = computed(() => {
    if (!currentMedia.value) return null
    return { index: media.value.indexOf(currentMedia.value) + 1, total: media.value.length }
  })
  /** Dernière action de la télécommande, avec son horodatage (tiré du journal). */
  const lastRemoteEvent = computed(() => journal.value.find((e) => e.source === 'remote' && e.action) ?? null)

  /**
   * Média et réglages **confirmés par le serveur**. L'aperçu se base dessus, pas
   * sur l'état optimiste local : sinon il serait demandé avant que le serveur
   * n'ait appliqué le changement (envoi différé), et resterait périmé.
   */
  const confirmedRender = ref<{ media: string; options: string } | null>(null)

  /** Aperçu converti par le serveur avec les réglages du panneau (PNG ou GIF). */
  const previewUrl = computed(() => {
    const c = confirmedRender.value
    return c ? api.previewUrl(c.media, c.options) : null
  })

  /**
   * Horloge de lecture du panneau en heure locale : l'aperçu affiche ainsi la
   * même frame que le panneau au même moment.
   */
  const playbackClock = ref<PlaybackClock | null>(null)

  function updateClock(d: DisplayState | null) {
    const playback = d?.playback
    if (!playback || !d?.server_time) {
      playbackClock.value = null
      return
    }
    const offset = Date.parse(d.server_time) - Date.now()
    const epochMs = Date.parse(playback.started_at) - offset
    const prev = playbackClock.value
    // Ignore les variations de quelques ms dues à la latence de chaque message.
    if (
      prev &&
      prev.pausedAtMs === playback.paused_at_ms &&
      prev.durationMs === playback.duration_ms &&
      Math.abs(prev.epochMs - epochMs) < 40
    )
      return
    playbackClock.value = { epochMs, pausedAtMs: playback.paused_at_ms, durationMs: playback.duration_ms }
  }

  /** État du panneau reçu du serveur (REST ou /ws/app). */
  function setServerDisplay(d: DisplayState | null) {
    display.value = d
    updateClock(d)
    const next = d?.current_media ? { media: d.current_media, options: JSON.stringify(d.options) } : null
    const prev = confirmedRender.value
    if (next?.media !== prev?.media || next?.options !== prev?.options) confirmedRender.value = next
  }

  // --- chargement ----------------------------------------------------------
  function report(e: unknown) {
    error.value = e instanceof Error ? e.message : String(e)
  }

  async function refreshDevices() {
    const devices = await api.devices()
    setServerDisplay(devices.display)
    remote.value = devices.remote
  }

  async function refreshMedia() {
    media.value = await api.media()
  }

  async function init() {
    active = true
    try {
      await Promise.all([refreshDevices(), refreshMedia()])
      serverReachable.value = true
    } catch {
      serverReachable.value = false
    } finally {
      loaded.value = true
    }
    connectSocket()
  }

  // --- temps réel (/ws/app) -------------------------------------------------
  function connectSocket() {
    clearTimeout(reconnectTimer)
    if (!active || socket) return
    socket = new WebSocket(appSocketUrl())
    socket.onopen = () => {
      // Le serveur rejoue tout le journal à chaque connexion.
      journal.value = []
      if (!serverReachable.value) void init()
    }
    socket.onmessage = (message) => {
      try {
        handleEvent(JSON.parse(message.data as string) as AppEvent)
      } catch (e) {
        console.warn('Message /ws/app invalide', e)
      }
    }
    socket.onclose = () => {
      socket = null
      if (active) reconnectTimer = setTimeout(connectSocket, RECONNECT_MS)
    }
  }

  function handleEvent(event: AppEvent) {
    switch (event.type) {
      case 'device_online':
      case 'device_offline':
        if (event.kind === 'display') setServerDisplay(event.device)
        else remote.value = event.device
        serverReachable.value = true
        break
      case 'display_state':
        setServerDisplay(event.display)
        break
      case 'journal':
        journal.value = [event.entry, ...journal.value].slice(0, JOURNAL_LIMIT)
        if (event.entry.source === 'remote' && event.entry.action && remote.value) {
          remote.value.last_action = event.entry.action
        }
        break
    }
  }

  // --- actions ---------------------------------------------------------------
  async function run(task: () => Promise<unknown>) {
    error.value = null
    try {
      await task()
    } catch (e) {
      report(e)
    }
  }

  const play = (mediaId: string) =>
    run(async () => {
      await api.play(mediaId)
      if (display.value) display.value.current_media = mediaId
    })

  const command = (action: DisplayCommand) => run(() => api.command(action))

  /**
   * Barre de progression : déplace tout de suite l'aperçu (horloge locale),
   * puis le panneau. `send` à faux pour un simple aperçu pendant le glissé.
   */
  function seek(positionMs: number, send = true) {
    const clock = playbackClock.value
    if (clock) {
      playbackClock.value =
        clock.pausedAtMs !== null
          ? { ...clock, pausedAtMs: positionMs }
          : { ...clock, epochMs: Date.now() - positionMs }
    }
    if (send) void run(() => api.seek(positionMs))
  }

  const togglePause = () => command(display.value?.paused ? 'resume' : 'pause')

  const sendBrightness = debounce((value: number) => void run(() => api.setBrightness(value)), 120)
  /** value : 0..1 */
  function setBrightness(value: number) {
    if (display.value) display.value.hw_brightness = Math.round(value * MAX_HW_BRIGHTNESS)
    sendBrightness(value)
  }

  const sendOptions = debounce((options: RenderOptions) => void run(() => api.setOptions(options)), 200)
  function updateOptions(patch: Partial<RenderOptions>) {
    if (!display.value) return
    display.value.options = { ...display.value.options, ...patch }
    sendOptions({ ...display.value.options })
  }

  function resetOptions() {
    if (!display.value) return
    display.value.options = structuredClone(DEFAULT_OPTIONS)
    void run(() => api.setOptions(structuredClone(DEFAULT_OPTIONS)))
  }

  const upload = (files: File[]) =>
    run(async () => {
      if (!files.length) return
      uploading.value = true
      uploadProgress.value = 0
      try {
        await api.upload(files, (ratio) => (uploadProgress.value = ratio))
        await refreshMedia()
      } finally {
        uploading.value = false
        uploadProgress.value = null
      }
    })

  const deleteMedia = (id: string) =>
    run(async () => {
      await api.deleteMedia(id)
      media.value = media.value.filter((m) => m.id !== id)
    })

  /** Déconnexion : coupe le temps réel et oublie les données. */
  function reset() {
    active = false
    clearTimeout(reconnectTimer)
    const s = socket
    socket = null
    s?.close()
    display.value = null
    remote.value = null
    media.value = []
    journal.value = []
    confirmedRender.value = null
    playbackClock.value = null
    loaded.value = false
    error.value = null
  }

  return {
    reset,
    display,
    remote,
    media,
    journal,
    serverReachable,
    loaded,
    error,
    uploading,
    uploadProgress,
    displayOnline,
    remoteOnline,
    brightness,
    currentMedia,
    galleryPosition,
    lastRemoteEvent,
    previewUrl,
    playbackClock,
    init,
    play,
    command,
    seek,
    togglePause,
    setBrightness,
    updateOptions,
    resetOptions,
    upload,
    deleteMedia,
  }
})

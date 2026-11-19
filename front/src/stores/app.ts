import { defineStore } from 'pinia'
import { computed, ref, watch } from 'vue'
import { api, appSocketUrl } from '@/api/client'
import type {
  AppEvent,
  ColorMode,
  DisplayCommand,
  DisplayState,
  FitMode,
  JournalEntry,
  Media,
  Preview,
  RemoteState,
  RenderOptions,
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

const JOURNAL_LIMIT = 50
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
  const journal = ref<JournalEntry[]>([])
  const preview = ref<Preview | null>(null)

  const serverReachable = ref(true)
  const loaded = ref(false)
  const error = ref<string | null>(null)
  const uploading = ref(false)

  let socket: WebSocket | null = null
  let reconnectTimer: ReturnType<typeof setTimeout> | undefined

  // --- dérivés -------------------------------------------------------------
  const displayOnline = computed(() => !!display.value?.online)
  const remoteOnline = computed(() => !!remote.value?.online)
  const currentMedia = computed(() => media.value.find((m) => m.id === display.value?.current_media) ?? null)
  const galleryPosition = computed(() => {
    if (!currentMedia.value) return null
    return { index: media.value.indexOf(currentMedia.value) + 1, total: media.value.length }
  })

  // --- chargement ----------------------------------------------------------
  function report(e: unknown) {
    error.value = e instanceof Error ? e.message : String(e)
  }

  async function refreshDevices() {
    const devices = await api.devices()
    display.value = devices.display
    remote.value = devices.remote
  }

  async function refreshMedia() {
    media.value = await api.media()
  }

  async function refreshJournal() {
    journal.value = (await api.journal()).slice(0, JOURNAL_LIMIT)
  }

  async function init() {
    try {
      await Promise.all([refreshDevices(), refreshMedia(), refreshJournal()])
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
    socket = new WebSocket(appSocketUrl())
    socket.onopen = () => {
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
      reconnectTimer = setTimeout(connectSocket, RECONNECT_MS)
    }
  }

  function handleEvent(event: AppEvent) {
    switch (event.type) {
      case 'state':
        display.value = event.display
        remote.value = event.remote
        serverReachable.value = true
        break
      case 'journal':
        journal.value = [event.entry, ...journal.value].slice(0, JOURNAL_LIMIT)
        break
      case 'gallery':
        void refreshMedia().catch(report)
        break
    }
  }

  // --- aperçu de la matrice -------------------------------------------------
  // Le serveur rend le média avec les options du panneau : on recharge quand
  // le média ou les options de rendu changent.
  const previewKey = computed(() =>
    display.value?.current_media ? `${display.value.current_media}|${JSON.stringify(display.value.options)}` : null,
  )
  let previewRequest = 0
  watch(
    previewKey,
    async (key) => {
      const id = ++previewRequest
      if (!key || !display.value?.current_media) {
        preview.value = null
        return
      }
      try {
        const result = await api.preview(display.value.current_media)
        if (id === previewRequest) preview.value = result
      } catch {
        if (id === previewRequest) preview.value = null
      }
    },
    { immediate: true },
  )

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

  const togglePause = () => command(display.value?.paused ? 'resume' : 'pause')

  const sendBrightness = debounce((value: number) => void run(() => api.setBrightness(value)), 120)
  function setBrightness(value: number) {
    if (display.value) display.value.brightness = value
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
      try {
        await api.upload(files)
        await refreshMedia()
      } finally {
        uploading.value = false
      }
    })

  const deleteMedia = (id: string) =>
    run(async () => {
      await api.deleteMedia(id)
      media.value = media.value.filter((m) => m.id !== id)
    })

  const renameMedia = (id: string, name: string) =>
    run(async () => {
      await api.renameMedia(id, name)
      const item = media.value.find((m) => m.id === id)
      if (item) item.name = name
    })

  const renameDevice = (kind: 'display' | 'remote', name: string) =>
    run(async () => {
      const device = kind === 'display' ? display.value : remote.value
      if (!device) return
      await api.renameDevice(device.id, name)
      device.name = name
    })

  const identify = () => run(() => api.identify())
  const restart = () => run(() => api.restart())

  const setRemoteTestMode = (enabled: boolean) =>
    run(async () => {
      await api.setRemoteTestMode(enabled)
      if (remote.value) remote.value.test_mode = enabled
    })

  return {
    display,
    remote,
    media,
    journal,
    preview,
    serverReachable,
    loaded,
    error,
    uploading,
    displayOnline,
    remoteOnline,
    currentMedia,
    galleryPosition,
    init,
    play,
    command,
    togglePause,
    setBrightness,
    updateOptions,
    resetOptions,
    upload,
    deleteMedia,
    renameMedia,
    renameDevice,
    identify,
    restart,
    setRemoteTestMode,
  }
})

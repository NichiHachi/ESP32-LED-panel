<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { PlaybackClock } from '@/types'

const props = defineProps<{
  /** Aperçu converti par le serveur : PNG (image fixe), GIF ou MP4 (vidéo). */
  src: string | null
  /** Taille de la matrice quand aucun aperçu n'est disponible */
  width: number
  height: number
  /** Luminosité matérielle 0..1 */
  brightness: number
  paused: boolean
  online: boolean
  /** Horloge du panneau : sans elle (hors ligne), l'aperçu tourne librement. */
  clock: PlaybackClock | null
}>()

const wrapper = ref<HTMLDivElement>()
const canvas = ref<HTMLCanvasElement>()

interface DecodedFrame {
  pixels: Uint8ClampedArray
  delay: number
}

// WebCodecs ImageDecoder (Chrome, Edge, Firefox récents) : pas encore dans lib.dom.
interface ImageDecoderLike {
  tracks: { ready: Promise<void>; selectedTrack: { frameCount: number } | null }
  decode(options: { frameIndex: number }): Promise<{ image: CanvasImageSource & { duration: number | null; close(): void } }>
  close(): void
}
type ImageDecoderCtor = new (init: { data: ReadableStream<Uint8Array> | ArrayBuffer; type: string }) => ImageDecoderLike

let frames: DecodedFrame[] = []
/** Début de chaque frame dans la boucle (ms) et durée totale. */
let offsets: number[] = []
let totalMs = 0
/** Horloge locale quand le panneau ne publie pas la sienne. */
let localEpoch = Date.now()
let cols = props.width
let rows = props.height
let frameIndex = 0
let timer: ReturnType<typeof setTimeout> | undefined
let observer: ResizeObserver | undefined
let decodeToken = 0

// Vidéo : lue par un élément <video> calé sur l'horloge du panneau ; chaque
// image est recopiée en LED (~30 fois par seconde).
let video: HTMLVideoElement | null = null
let videoUrl: string | null = null
let videoPixels: Uint8ClampedArray | null = null
let videoLoop = 0
let lastVideoDraw = 0
const VIDEO_DRAW_MS = 33
/** Écart toléré avant de recaler la vidéo sur l'horloge (lecture). */
const VIDEO_DRIFT_MS = 250

function stopVideo() {
  cancelAnimationFrame(videoLoop)
  if (video) {
    video.pause()
    video.removeAttribute('src')
    video.load()
  }
  if (videoUrl) URL.revokeObjectURL(videoUrl)
  video = null
  videoUrl = null
  videoPixels = null
}

async function setupVideo(blob: Blob, token: number) {
  const url = URL.createObjectURL(blob)
  const el = document.createElement('video')
  el.muted = true
  el.playsInline = true
  el.loop = true
  el.preload = 'auto'
  el.src = url
  try {
    await new Promise<void>((resolve, reject) => {
      el.addEventListener('loadeddata', () => resolve(), { once: true })
      el.addEventListener('error', () => reject(new Error('vidéo illisible')), { once: true })
    })
  } catch (e) {
    URL.revokeObjectURL(url)
    throw e
  }
  if (token !== decodeToken) {
    URL.revokeObjectURL(url)
    return
  }
  video = el
  videoUrl = url
  frames = []
  cols = el.videoWidth || props.width
  rows = el.videoHeight || props.height
  totalMs = (el.duration || 0) * 1000
  localEpoch = Date.now()
  runVideo()
}

/** Cale la vidéo sur l'horloge : figée sur la position en pause, recalée si elle dérive. */
function syncVideo(el: HTMLVideoElement) {
  const duration = props.clock?.durationMs || (el.duration || 0) * 1000
  const elapsed = elapsedMs()
  if (elapsed === null || duration <= 0) {
    el.pause()
    return
  }
  const target = ((elapsed % duration) + duration) % duration
  const current = el.currentTime * 1000
  const frozen = props.clock ? props.clock.pausedAtMs !== null : false
  if (frozen) {
    if (!el.paused) el.pause()
    if (Math.abs(current - target) > 20) el.currentTime = target / 1000
    return
  }
  if (el.paused) void el.play().catch(() => {})
  let drift = target - current
  if (drift > duration / 2) drift -= duration
  if (drift < -duration / 2) drift += duration
  if (Math.abs(drift) > VIDEO_DRIFT_MS) el.currentTime = target / 1000
}

function runVideo() {
  const el = video
  if (!el) return
  const now = performance.now()
  if (now - lastVideoDraw >= VIDEO_DRAW_MS) {
    lastVideoDraw = now
    syncVideo(el)
    if (el.readyState >= 2) {
      videoPixels = pixelsOf(el, cols, rows)
      draw()
    }
  }
  videoLoop = requestAnimationFrame(runVideo)
}

function pixelsOf(source: CanvasImageSource, w: number, h: number): Uint8ClampedArray {
  const off = document.createElement('canvas')
  off.width = w
  off.height = h
  const ctx = off.getContext('2d', { willReadFrequently: true })!
  ctx.imageSmoothingEnabled = false
  ctx.drawImage(source, 0, 0, w, h)
  return ctx.getImageData(0, 0, w, h).data
}

async function decodeAnimated(blob: Blob, Decoder: ImageDecoderCtor) {
  const decoder = new Decoder({ data: await blob.arrayBuffer(), type: blob.type })
  try {
    await decoder.tracks.ready
    const count = decoder.tracks.selectedTrack?.frameCount ?? 1
    const result: DecodedFrame[] = []
    let size = { w: 0, h: 0 }
    for (let i = 0; i < count; i++) {
      const { image } = await decoder.decode({ frameIndex: i })
      const vf = image as unknown as { displayWidth: number; displayHeight: number }
      size = { w: vf.displayWidth, h: vf.displayHeight }
      result.push({ pixels: pixelsOf(image, size.w, size.h), delay: Math.max((image.duration ?? 100_000) / 1000, 20) })
      image.close()
    }
    return { frames: result, ...size }
  } finally {
    decoder.close()
  }
}

async function decodeStill(blob: Blob) {
  const bitmap = await createImageBitmap(blob)
  try {
    return { frames: [{ pixels: pixelsOf(bitmap, bitmap.width, bitmap.height), delay: 0 }], w: bitmap.width, h: bitmap.height }
  } finally {
    bitmap.close()
  }
}

async function loadPreview(src: string | null) {
  const token = ++decodeToken
  clearTimeout(timer)
  stopVideo()
  if (!src) {
    frames = []
    cols = props.width
    rows = props.height
    draw()
    return
  }
  try {
    const response = await fetch(src)
    if (!response.ok) throw new Error(`aperçu ${response.status}`)
    const blob = await response.blob()
    if (token !== decodeToken) return
    if (blob.type.startsWith('video/')) {
      await setupVideo(blob, token)
      return
    }
    const Decoder = (window as unknown as { ImageDecoder?: ImageDecoderCtor }).ImageDecoder
    const decoded = blob.type === 'image/gif' && Decoder ? await decodeAnimated(blob, Decoder) : await decodeStill(blob)
    if (token !== decodeToken) return
    frames = decoded.frames
    offsets = []
    totalMs = 0
    for (const f of frames) {
      offsets.push(totalMs)
      totalMs += Math.max(f.delay, 1)
    }
    localEpoch = Date.now()
    cols = decoded.w
    rows = decoded.h
    frameIndex = 0
    play()
  } catch {
    if (token !== decodeToken) return
    frames = []
    draw()
  }
}

/** Temps écoulé dans l'animation, d'après l'horloge du panneau si elle existe. */
function elapsedMs(): number | null {
  const clock = props.clock
  if (clock) return clock.pausedAtMs ?? Date.now() - clock.epochMs
  return props.paused ? null : Date.now() - localEpoch
}

/** Frame à afficher et temps restant avant la suivante. */
function frameAt(elapsed: number): [number, number] {
  const t = ((elapsed % totalMs) + totalMs) % totalMs
  let index = 0
  while (index + 1 < offsets.length && offsets[index + 1] <= t) index++
  const end = index + 1 < offsets.length ? offsets[index + 1] : totalMs
  return [index, end - t]
}

function play() {
  clearTimeout(timer)
  if (video) return // la boucle vidéo suit l'horloge d'elle-même
  if (frames.length < 2 || totalMs === 0) {
    frameIndex = 0
    draw()
    return
  }
  const elapsed = elapsedMs()
  if (elapsed === null) {
    // Pause sans horloge du panneau : on fige la frame courante.
    draw()
    return
  }
  const [index, remaining] = frameAt(elapsed)
  frameIndex = index
  draw()
  const frozen = props.clock ? props.clock.pausedAtMs !== null : false
  if (!frozen) timer = setTimeout(play, Math.max(remaining, 5))
}

function draw() {
  const el = canvas.value
  const box = wrapper.value
  if (!el || !box) return
  const dpr = window.devicePixelRatio || 1
  const cssWidth = box.clientWidth
  const cssHeight = (cssWidth * rows) / cols
  el.style.height = `${cssHeight}px`
  el.width = Math.round(cssWidth * dpr)
  el.height = Math.round(cssHeight * dpr)
  const ctx = el.getContext('2d')!
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
  ctx.clearRect(0, 0, cssWidth, cssHeight)

  const pw = cssWidth / cols
  const ph = cssHeight / rows
  const radius = Math.min(pw, ph) * 0.42
  const pixels = video ? videoPixels : frames[frameIndex]?.pixels
  // La luminosité matérielle assombrit les LED ; on garde un minimum visible.
  const gain = props.online ? 0.25 + 0.75 * Math.min(Math.max(props.brightness, 0), 1) : 0.35

  for (let y = 0; y < rows; y++) {
    for (let x = 0; x < cols; x++) {
      let r = 32
      let g = 33
      let b = 44
      if (pixels) {
        const i = (y * cols + x) * 4
        r = Math.max(pixels[i] * gain, 24)
        g = Math.max(pixels[i + 1] * gain, 25)
        b = Math.max(pixels[i + 2] * gain, 34)
      }
      ctx.fillStyle = `rgb(${r | 0},${g | 0},${b | 0})`
      ctx.beginPath()
      ctx.arc(x * pw + pw / 2, y * ph + ph / 2, radius, 0, Math.PI * 2)
      ctx.fill()
    }
  }
}

watch(() => props.src, loadPreview)
watch(
  () => props.paused,
  (paused) => {
    // Sans horloge du panneau : reprise là où l'aperçu s'était figé.
    if (!paused && !props.clock) localEpoch = Date.now() - (offsets[frameIndex] ?? 0)
    play()
  },
)
watch(() => props.clock, play)
watch(() => [props.brightness, props.online], draw)

onMounted(() => {
  observer = new ResizeObserver(() => draw())
  if (wrapper.value) observer.observe(wrapper.value)
  void loadPreview(props.src)
})

onBeforeUnmount(() => {
  clearTimeout(timer)
  stopVideo()
  observer?.disconnect()
  decodeToken++
})
</script>

<template>
  <div class="matrix" :class="{ offline: !online }">
    <div ref="wrapper" class="matrix-inner">
      <canvas ref="canvas" role="img" :aria-label="`Aperçu de la matrice ${width} × ${height}`" data-testid="led-canvas" />
    </div>
    <span v-if="!online" class="matrix-overlay">Panneau hors ligne</span>
  </div>
</template>

<style scoped>
.matrix {
  position: relative;
  padding: 10px;
  border-radius: 10px;
  background: var(--matrix-bg);
}

.matrix-inner {
  width: 100%;
}

canvas {
  display: block;
  width: 100%;
}

.matrix-overlay {
  position: absolute;
  inset: 50% auto auto 50%;
  transform: translate(-50%, -50%);
  padding: 8px 16px;
  border-radius: 8px;
  background: rgb(13 14 19 / 0.85);
  color: #fff;
  font-size: 14px;
  font-weight: 700;
}
</style>

<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { Preview } from '@/types'

const props = defineProps<{
  preview: Preview | null
  /** Taille de la matrice quand aucun aperçu n'est disponible */
  width: number
  height: number
  /** Luminosité matérielle 0..1 */
  brightness: number
  paused: boolean
  online: boolean
}>()

const wrapper = ref<HTMLDivElement>()
const canvas = ref<HTMLCanvasElement>()

interface DecodedFrame {
  pixels: Uint8ClampedArray
  delay: number
}

let frames: DecodedFrame[] = []
let cols = props.width
let rows = props.height
let frameIndex = 0
let timer: ReturnType<typeof setTimeout> | undefined
let observer: ResizeObserver | undefined
let decodeToken = 0

function decode(base64: string, w: number, h: number): Promise<Uint8ClampedArray> {
  return new Promise((resolve, reject) => {
    const img = new Image()
    img.onload = () => {
      const off = document.createElement('canvas')
      off.width = w
      off.height = h
      const ctx = off.getContext('2d', { willReadFrequently: true })!
      ctx.imageSmoothingEnabled = false
      ctx.drawImage(img, 0, 0, w, h)
      resolve(ctx.getImageData(0, 0, w, h).data)
    }
    img.onerror = () => reject(new Error('Frame illisible'))
    img.src = `data:image/png;base64,${base64}`
  })
}

async function loadPreview(preview: Preview | null) {
  const token = ++decodeToken
  clearTimeout(timer)
  if (!preview || preview.frames.length === 0) {
    frames = []
    cols = props.width
    rows = props.height
    draw()
    return
  }
  try {
    const decoded = await Promise.all(
      preview.frames.map(async (f) => ({
        pixels: await decode(f.png_base64, preview.width, preview.height),
        delay: Math.max(f.delay_ms, 20),
      })),
    )
    if (token !== decodeToken) return
    frames = decoded
    cols = preview.width
    rows = preview.height
    frameIndex = 0
    play()
  } catch {
    if (token === decodeToken) frames = []
    draw()
  }
}

function play() {
  clearTimeout(timer)
  draw()
  if (props.paused || frames.length < 2) return
  timer = setTimeout(() => {
    frameIndex = (frameIndex + 1) % frames.length
    play()
  }, frames[frameIndex].delay)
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
  const pixels = frames[frameIndex]?.pixels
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

watch(() => props.preview, loadPreview)
watch(() => props.paused, play)
watch(() => [props.brightness, props.online], draw)

onMounted(() => {
  observer = new ResizeObserver(() => draw())
  if (wrapper.value) observer.observe(wrapper.value)
  void loadPreview(props.preview)
})

onBeforeUnmount(() => {
  clearTimeout(timer)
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

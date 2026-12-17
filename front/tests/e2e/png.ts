import { deflateSync } from 'node:zlib'

type Rgb = [number, number, number]

const CRC_TABLE = Array.from({ length: 256 }, (_, n) => {
  let c = n
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
  return c >>> 0
})

function crc32(buf: Buffer): number {
  let c = 0xffffffff
  for (const byte of buf) c = CRC_TABLE[(c ^ byte) & 0xff] ^ (c >>> 8)
  return (c ^ 0xffffffff) >>> 0
}

function chunk(type: string, data: Buffer): Buffer {
  const len = Buffer.alloc(4)
  len.writeUInt32BE(data.length)
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data])
  const crc = Buffer.alloc(4)
  crc.writeUInt32BE(crc32(body))
  return Buffer.concat([len, body, crc])
}

/** Encode une image RGB en PNG (sans dépendance). */
export function makePng(width: number, height: number, pixel: (x: number, y: number) => Rgb): Buffer {
  const raw = Buffer.alloc((width * 3 + 1) * height)
  for (let y = 0; y < height; y++) {
    const row = y * (width * 3 + 1)
    raw[row] = 0
    for (let x = 0; x < width; x++) {
      const [r, g, b] = pixel(x, y)
      raw.set([r, g, b], row + 1 + x * 3)
    }
  }
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(width, 0)
  ihdr.writeUInt32BE(height, 4)
  ihdr[8] = 8 // profondeur
  ihdr[9] = 2 // RGB
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw)),
    chunk('IEND', Buffer.alloc(0)),
  ])
}

/** Scène pixel-art de la maquette : ciel, soleil, sol, personnage. */
export function scenePng(width = 64, height = 32): Buffer {
  return makePng(width, height, (i, j) => {
    let c: Rgb = [38 + j * 3, 28 + j * 2, 105 + j * 2]
    if ((i - width * 0.72) ** 2 + (j - height * 0.32) ** 2 < (height * 0.2) ** 2) c = [255, 190, 60]
    const ground = height * 0.74 - (i >= 18 && i <= 30 ? 2 : 0) - (i >= 14 && i <= 34 ? 1 : 0)
    if (j > ground) c = [30, 135 + ((i * 7) % 40), 70]
    if (i >= 22 && i <= 25 && j >= height * 0.5 && j <= height * 0.62 - 1) c = [235, 80, 80]
    if (i >= 23 && i <= 24 && j >= height * 0.44 && j < height * 0.5) c = [250, 210, 170]
    return c
  })
}

/** Vignette : motif de blocs dans une couleur donnée. */
export function thumbnailPng(color: Rgb, seed: number): Buffer {
  return makePng(5, 5, (a, b) => ((a * 3 + b * 5 + seed) % 3 ? color : [255, 255, 255]))
}

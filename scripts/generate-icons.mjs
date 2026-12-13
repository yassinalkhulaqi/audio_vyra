// Generate simple, deterministic PNG icons for AURIVO without external deps.
// Run with: node scripts/generate-icons.mjs
import { deflateSync } from 'node:zlib';
import { writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const outDir = join(here, '..', 'apps', 'desktop', 'src-tauri', 'icons');

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32(bytes) {
  let c = 0xffffffff;
  for (const byte of bytes) c = CRC_TABLE[(c ^ byte) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const typeBytes = Buffer.from(type, 'ascii');
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBytes, data])));
  return Buffer.concat([length, typeBytes, data, crc]);
}

// Signed distance from a point to a centred rounded box.
function roundedBox(px, py, halfW, halfH, radius) {
  const qx = Math.abs(px) - (halfW - radius);
  const qy = Math.abs(py) - (halfH - radius);
  const outside = Math.hypot(Math.max(qx, 0), Math.max(qy, 0));
  return outside + Math.min(Math.max(qx, qy), 0) - radius;
}

// Signed distance from a point to a vertical capsule (rounded bar).
function capsule(px, py, halfW, halfH) {
  const segment = Math.max(halfH - halfW, 0);
  return Math.hypot(px, Math.max(Math.abs(py) - segment, 0)) - halfW;
}

function mix(a, b, t) {
  return [
    Math.round(a[0] + (b[0] - a[0]) * t),
    Math.round(a[1] + (b[1] - a[1]) * t),
    Math.round(a[2] + (b[2] - a[2]) * t),
  ];
}

// Brand mark: a rounded dark tile with a symmetric five-bar voice waveform.
function pixel(size, x, y) {
  const u = (x + 0.5) / size - 0.5;
  const v = (y + 0.5) / size - 0.5;
  const aa = 1 / size;

  const tile = roundedBox(u, v, 0.46, 0.46, 0.16);
  const tileCoverage = Math.max(0, Math.min(1, 0.5 - tile / aa));
  if (tileCoverage === 0) return [0, 0, 0, 0];

  const top = [20, 27, 36];
  const bottom = [8, 11, 16];
  let rgb = mix(top, bottom, v + 0.5);

  const bars = [
    [-0.26, 0.09, [46, 160, 67]],
    [-0.13, 0.19, [56, 192, 96]],
    [0.0, 0.30, [198, 255, 214]],
    [0.13, 0.19, [56, 192, 96]],
    [0.26, 0.09, [46, 160, 67]],
  ];
  for (const [offset, halfHeight, color] of bars) {
    const d = capsule(u - offset, v, 0.038, halfHeight);
    const coverage = Math.max(0, Math.min(1, 0.5 - d / aa));
    if (coverage > 0) rgb = mix(rgb, color, coverage);
  }

  return [rgb[0], rgb[1], rgb[2], Math.round(tileCoverage * 255)];
}

function makePng(size) {
  const raw = Buffer.alloc(size * (1 + size * 4));
  for (let y = 0; y < size; y++) {
    const row = y * (1 + size * 4);
    raw[row] = 0;
    for (let x = 0; x < size; x++) {
      const [r, g, b, a] = pixel(size, x, y);
      const offset = row + 1 + x * 4;
      raw[offset] = r;
      raw[offset + 1] = g;
      raw[offset + 2] = b;
      raw[offset + 3] = a;
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  return Buffer.concat([
    signature,
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

// Windows icon container with PNG-compressed entries (Vista and later).
function makeIco(sizes) {
  const entries = sizes.map((size) => ({ size, png: makePng(size) }));
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(entries.length, 4);
  const directory = Buffer.alloc(16 * entries.length);
  let offset = header.length + directory.length;
  entries.forEach((entry, index) => {
    const at = index * 16;
    directory[at] = entry.size >= 256 ? 0 : entry.size;
    directory[at + 1] = entry.size >= 256 ? 0 : entry.size;
    directory.writeUInt16LE(1, at + 4);
    directory.writeUInt16LE(32, at + 6);
    directory.writeUInt32LE(entry.png.length, at + 8);
    directory.writeUInt32LE(offset, at + 12);
    offset += entry.png.length;
  });
  return Buffer.concat([header, directory, ...entries.map((entry) => entry.png)]);
}

mkdirSync(outDir, { recursive: true });
for (const [name, size] of [
  ['32x32.png', 32],
  ['128x128.png', 128],
  ['128x128@2x.png', 256],
  ['icon.png', 512],
]) {
  const path = join(outDir, name);
  writeFileSync(path, makePng(size));
  console.log(`wrote ${path}`);
}
const icoPath = join(outDir, 'icon.ico');
writeFileSync(icoPath, makeIco([16, 32, 48, 256]));
console.log(`wrote ${icoPath}`);

/**
 * Pixel Forge — Zero-dependency pixel-art compiler for Godot 4 (ChiquitoVania).
 *
 * Reads JSON pixel-grid definitions from `art_src/` and compiles them into
 * 1:1 RGBA PNGs (single sprites, spritesheets, or tilesets) under `assets/`.
 *
 * Usage:
 *   node tools/pixel_forge.mjs            # compile all art_src/*.json
 *   node tools/pixel_forge.mjs hero.json  # compile a specific file
 */

import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const ROOT = path.resolve(import.meta.dirname, "..");
const ART_SRC_DIR = path.join(ROOT, "art_src");
const PALETTE_PATH = path.join(ROOT, "tools", "palette.json");

// Precompute CRC32 table for PNG chunks
const CRC_TABLE = new Uint32Array(256);
for (let n = 0; n < 256; n++) {
  let c = n;
  for (let k = 0; k < 8; k++) {
    c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  }
  CRC_TABLE[n] = c >>> 0;
}

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function makeChunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const typeBuf = Buffer.from(type, "ascii");
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crcBuf]);
}

function encodePNG(width, height, rgba) {
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);

  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // color type: RGBA
  ihdr[10] = 0; // compression
  ihdr[11] = 0; // filter
  ihdr[12] = 0; // interlace

  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    const rowStart = y * (stride + 1);
    raw[rowStart] = 0; // filter type None
    rgba.copy(raw, rowStart + 1, y * stride, (y + 1) * stride);
  }

  const compressed = zlib.deflateSync(raw, { level: 9 });

  return Buffer.concat([
    signature,
    makeChunk("IHDR", ihdr),
    makeChunk("IDAT", compressed),
    makeChunk("IEND", Buffer.alloc(0)),
  ]);
}

function parseHexColor(hex) {
  const clean = hex.replace(/^#/, "");
  if (clean.length === 6) {
    return [
      parseInt(clean.slice(0, 2), 16),
      parseInt(clean.slice(2, 4), 16),
      parseInt(clean.slice(4, 6), 16),
      255,
    ];
  }
  if (clean.length === 8) {
    return [
      parseInt(clean.slice(0, 2), 16),
      parseInt(clean.slice(2, 4), 16),
      parseInt(clean.slice(4, 6), 16),
      parseInt(clean.slice(6, 8), 16),
    ];
  }
  throw new Error(`Invalid hex color: ${hex}`);
}

function loadPalette(overrides = {}) {
  const base = JSON.parse(fs.readFileSync(PALETTE_PATH, "utf8"));
  const merged = { ...base, ...overrides };
  const map = new Map();
  for (const [key, val] of Object.entries(merged)) {
    if (key.startsWith("_")) continue;
    map.set(key, parseHexColor(val));
  }
  return map;
}

/**
 * Renders an array of string rows into an RGBA Buffer.
 * Validates exact cell dimensions (width x height).
 */
function renderGrid(rows, width, height, palette, label) {
  if (rows.length !== height) {
    throw new Error(`${label}: expected ${height} rows, got ${rows.length}`);
  }
  const buf = Buffer.alloc(width * height * 4);
  for (let y = 0; y < height; y++) {
    const row = rows[y];
    if (row.length !== width) {
      throw new Error(
        `${label} row ${y}: expected length ${width}, got ${row.length}`
      );
    }
    for (let x = 0; x < width; x++) {
      const ch = row[x];
      const rgba = palette.get(ch);
      if (!rgba) {
        throw new Error(`${label} (${x},${y}): unknown palette key '${ch}'`);
      }
      const idx = (y * width + x) * 4;
      buf[idx] = rgba[0];
      buf[idx + 1] = rgba[1];
      buf[idx + 2] = rgba[2];
      buf[idx + 3] = rgba[3];
    }
  }
  return buf;
}

function blit(dest, destW, src, srcW, srcH, dx, dy) {
  for (let y = 0; y < srcH; y++) {
    const srcStart = y * srcW * 4;
    const destStart = ((dy + y) * destW + dx) * 4;
    src.copy(dest, destStart, srcStart, srcStart + srcW * 4);
  }
}

function compileAsset(filePath) {
  const spec = JSON.parse(fs.readFileSync(filePath, "utf8"));
  const palette = loadPalette(spec.palette || {});
  const cellW = spec.width;
  const cellH = spec.height;
  const outPath = path.join(ROOT, spec.output);

  let sheetW = cellW;
  let sheetH = cellH;
  let canvas;

  if (spec.frames) {
    const cols = spec.columns || spec.frames.length;
    const rows = Math.ceil(spec.frames.length / cols);
    sheetW = cols * cellW;
    sheetH = rows * cellH;
    canvas = Buffer.alloc(sheetW * sheetH * 4);

    spec.frames.forEach((frame, i) => {
      const col = i % cols;
      const row = Math.floor(i / cols);
      const grid = Array.isArray(frame) ? frame : frame.pixels;
      const buf = renderGrid(grid, cellW, cellH, palette, `${spec.output}#${i}`);
      blit(canvas, sheetW, buf, cellW, cellH, col * cellW, row * cellH);
    });
  } else if (spec.tiles) {
    const cols = spec.columns;
    const rows = spec.rows;
    sheetW = cols * cellW;
    sheetH = rows * cellH;
    canvas = Buffer.alloc(sheetW * sheetH * 4);

    for (const tile of spec.tiles) {
      const buf = renderGrid(
        tile.pixels,
        cellW,
        cellH,
        palette,
        `${spec.output}[${tile.col},${tile.row}]`
      );
      blit(canvas, sheetW, buf, cellW, cellH, tile.col * cellW, tile.row * cellH);
    }
  } else if (spec.pixels) {
    canvas = renderGrid(spec.pixels, cellW, cellH, palette, spec.output);
  } else {
    throw new Error(`${filePath}: must define 'pixels', 'frames', or 'tiles'`);
  }

  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, encodePNG(sheetW, sheetH, canvas));
  console.log(
    `Compiled ${path.relative(ROOT, filePath)} -> ${spec.output} (${sheetW}x${sheetH})`
  );
}

function main() {
  if (!fs.existsSync(ART_SRC_DIR)) {
    console.log("No art_src/ directory found.");
    return;
  }

  const args = process.argv.slice(2);
  const files =
    args.length > 0
      ? args.map((f) => (path.isAbsolute(f) ? f : path.join(ART_SRC_DIR, f)))
      : fs
          .readdirSync(ART_SRC_DIR)
          .filter((f) => f.endsWith(".json"))
          .sort()
          .map((f) => path.join(ART_SRC_DIR, f));

  for (const file of files) {
    compileAsset(file);
  }
}

main();

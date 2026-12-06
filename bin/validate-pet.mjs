import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { extname, join, resolve, sep } from 'node:path';

const target = process.argv[2];
if (!target) {
  console.error('Usage: node validate-pet.mjs <pet-folder>');
  process.exit(1);
}

const dir = resolve(target);
const manifestPath = join(dir, 'pet.json');
if (!existsSync(manifestPath)) {
  console.error('FAIL: Missing pet.json in', dir);
  process.exit(1);
}

let manifest;
try {
  manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
} catch (e) {
  console.error('FAIL: Invalid pet.json:', e.message);
  process.exit(1);
}

if (!manifest.id || !/^[a-zA-Z0-9][a-zA-Z0-9._-]*$/.test(manifest.id)) {
  console.error('FAIL: Invalid or missing "id" in pet.json');
  process.exit(1);
}

const rel = String(manifest.spritesheetPath || 'spritesheet.webp');
let realDir = '';
let sheetPath = '';
try {
  realDir = realpathSync(dir);
  const candidate = resolve(dir, rel);
  if (existsSync(candidate)) sheetPath = realpathSync(candidate);
} catch {}
if (!sheetPath || !sheetPath.startsWith(realDir + sep)) {
  console.error('FAIL: Spritesheet not found or outside pet dir:', rel);
  process.exit(1);
}

const ext = extname(sheetPath).toLowerCase();
if (ext !== '.png' && ext !== '.webp') {
  console.error('FAIL: Unsupported spritesheet extension:', ext);
  process.exit(1);
}

const buf = readFileSync(sheetPath);
let w = 0, h = 0;

if (ext === '.png' && buf.length >= 24 && buf.toString('ascii', 1, 4) === 'PNG') {
  w = buf.readUInt32BE(16);
  h = buf.readUInt32BE(20);
} else if (ext === '.webp' && buf.length >= 30 && buf.toString('ascii', 0, 4) === 'RIFF') {
  const chunk = buf.toString('ascii', 12, 16);
  if (chunk === 'VP8X') {
    w = 1 + (buf[24] | (buf[25] << 8) | (buf[26] << 16));
    h = 1 + (buf[27] | (buf[28] << 8) | (buf[29] << 16));
  } else if (chunk === 'VP8L') {
    const bits = buf.readUInt32LE(21);
    w = (bits & 0x3fff) + 1;
    h = ((bits >> 14) & 0x3fff) + 1;
  } else if (chunk === 'VP8 ') {
    w = buf.readUInt16LE(26) & 0x3fff;
    h = buf.readUInt16LE(28) & 0x3fff;
  }
}

if (w <= 0 || h <= 0) {
  console.error('FAIL: Could not read image dimensions from', sheetPath);
  process.exit(1);
}

const validV1 = (w === 1536 && h === 1872);
const validV2 = (w === 1536 && h === 2288);
if (!validV1 && !validV2 && (w % 8 !== 0)) {
  console.error(`FAIL: Unexpected dimensions ${w}x${h} (expected 1536x2288 for v2 or 1536x1872 for v1)`);
  process.exit(1);
}

console.log(`PASS: ${manifest.displayName || manifest.id} (${manifest.id}) — ${w}x${h} ${ext.slice(1).toUpperCase()} (${(buf.length / 1024).toFixed(1)} KB)`);

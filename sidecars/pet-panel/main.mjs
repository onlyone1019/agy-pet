import { randomBytes, timingSafeEqual } from 'node:crypto';
import { createServer } from 'node:http';
import { spawn, execFile } from 'node:child_process';
import { promisify } from 'node:util';
import {
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync
} from 'node:fs';
import { homedir } from 'node:os';
import { basename, dirname, extname, join, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const execFileAsync = promisify(execFile);
const __dirname = dirname(fileURLToPath(import.meta.url));
const PLUGIN_DIR = resolve(__dirname, '..', '..');

const DATA_ROOT = join(homedir(), '.antigravity');
const PETS_DIR = join(DATA_ROOT, 'pets');
const RUN_DIR = join(DATA_ROOT, 'run');
const CMDS_DIR = join(RUN_DIR, 'cmds');
const CONFIG_FILE = join(DATA_ROOT, 'pet-config.json');
const PID_FILE = join(RUN_DIR, 'pet.pid');
const STATE_FILE = join(RUN_DIR, 'state.json');
const HEARTBEAT_FILE = join(RUN_DIR, 'sidecar.hb');

mkdirSync(PETS_DIR, { recursive: true });
mkdirSync(CMDS_DIR, { recursive: true, mode: 0o700 });

// Auto-provision built-in default mascot (agy-spark) if user's pets directory is empty
try {
  const defaultPetSrc = join(PLUGIN_DIR, 'default-pets', 'agy-spark');
  if (existsSync(defaultPetSrc) && readdirSync(PETS_DIR).filter(n => !n.startsWith('.')).length === 0) {
    cpSync(defaultPetSrc, join(PETS_DIR, 'agy-spark'), { recursive: true });
  }
} catch {}

function sleepSync(ms) {
  try {
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
  } catch {}
}

function atomicWriteJson(targetPath, obj, mode) {
  const tmp = `${targetPath}.${process.pid}.${randomBytes(4).toString('hex')}.tmp`;
  const opts = mode ? { encoding: 'utf8', mode } : 'utf8';
  writeFileSync(tmp, JSON.stringify(obj) + '\n', opts);
  for (let i = 0; i < 3; i++) {
    try {
      renameSync(tmp, targetPath);
      return;
    } catch (err) {
      if (i === 2) {
        try { rmSync(tmp, { force: true }); } catch {}
        throw err;
      }
      sleepSync(15);
    }
  }
}

function touchHeartbeat() {
  try {
    writeFileSync(HEARTBEAT_FILE, `${process.pid}\n`, 'utf8');
  } catch {}
}
touchHeartbeat();
const heartbeatTimer = setInterval(touchHeartbeat, 2000);
heartbeatTimer.unref?.();

const DEFAULT_CONFIG = {
  enabled: true,
  selectedPetId: null,
  scale: 0.75,
  opacity: 1.0,
  autoPatrol: false,
  mouseLook: true,
  showBubble: true
};

mkdirSync(PETS_DIR, { recursive: true });

if (process.env.ANTIGRAVITY_LS_ADDRESS && process.env.ANTIGRAVITY_CSRF_TOKEN) {
  try {
    atomicWriteJson(join(RUN_DIR, 'ls.json'), {
      lsAddress: process.env.ANTIGRAVITY_LS_ADDRESS,
      csrfToken: process.env.ANTIGRAVITY_CSRF_TOKEN,
      projectId: process.env.ANTIGRAVITY_PROJECT_ID || ''
    }, 0o600);
  } catch {}
}

function resolveAppBin() {
  const arch = process.arch;
  const candidates = process.platform === 'win32'
    ? [
        join(PLUGIN_DIR, 'bin', `desktop-pet-win32-${arch}.exe`),
        join(PLUGIN_DIR, 'bin', 'desktop-pet-win32-x64.exe'),
        join(PLUGIN_DIR, 'bin', 'desktop-pet-win32.exe'),
        join(PLUGIN_DIR, 'tauri-pet', 'target', 'release', 'desktop-pet.exe')
      ]
    : process.platform === 'darwin'
      ? [
          join(PLUGIN_DIR, 'bin', `desktop-pet-darwin-${arch}`),
          join(PLUGIN_DIR, 'bin', 'desktop-pet-darwin'),
          join(PLUGIN_DIR, 'tauri-pet', 'target', 'release', 'desktop-pet')
        ]
      : [
          join(PLUGIN_DIR, 'bin', `desktop-pet-linux-${arch}`),
          join(PLUGIN_DIR, 'bin', 'desktop-pet-linux'),
          join(PLUGIN_DIR, 'tauri-pet', 'target', 'release', 'desktop-pet')
        ];
  return candidates.find(p => existsSync(p)) || null;
}

function loadConfig() {
  try {
    if (existsSync(CONFIG_FILE)) {
      const parsed = JSON.parse(readFileSync(CONFIG_FILE, 'utf8'));
      return { ...DEFAULT_CONFIG, ...parsed };
    }
  } catch {}
  return { ...DEFAULT_CONFIG };
}

function saveConfig(next) {
  mkdirSync(DATA_ROOT, { recursive: true });
  const merged = { ...loadConfig(), ...next };
  atomicWriteJson(CONFIG_FILE, merged);
  return merged;
}

function clearPendingCmds() {
  try {
    for (const name of readdirSync(CMDS_DIR)) {
      if (name.startsWith('cmd-') && name.endsWith('.json')) {
        try { rmSync(join(CMDS_DIR, name), { force: true }); } catch {}
      }
    }
  } catch {}
}

function sendPetCmd(payload) {
  mkdirSync(CMDS_DIR, { recursive: true, mode: 0o700 });
  const name = `cmd-${Date.now()}-${randomBytes(4).toString('hex')}.json`;
  const tmp = join(CMDS_DIR, `.${name}.tmp`);
  writeFileSync(tmp, JSON.stringify(payload) + '\n', 'utf8');
  renameSync(tmp, join(CMDS_DIR, name));
}

function sendPetState(state, label = '') {
  const payload = { state, label, detail: label, ts: Math.floor(Date.now() / 1000) };
  atomicWriteJson(STATE_FILE, payload);
}

let spawningUntil = 0;

function getRunningPid() {
  try {
    if (!existsSync(PID_FILE)) return null;
    const pid = Number(readFileSync(PID_FILE, 'utf8').trim());
    if (!Number.isInteger(pid) || pid <= 0) return null;
    process.kill(pid, 0);
    return pid;
  } catch {
    return null;
  }
}

function startPetProcess() {
  const existing = getRunningPid();
  if (existing) {
    sendPetCmd({ action: 'show' });
    return { running: true, pid: existing };
  }
  if (Date.now() < spawningUntil) {
    return { running: true, pid: null };
  }
  const appBin = resolveAppBin();
  if (!appBin) {
    return {
      running: false,
      error: process.platform === 'win32'
        ? '未找到 Windows 悬浮窗程序，请在 tauri-pet 目录运行 cargo build --release'
        : '未找到桌面悬浮窗程序，请在 tauri-pet 目录运行 cargo build --release'
    };
  }
  spawningUntil = Date.now() + 2500;
  clearPendingCmds();
  touchHeartbeat();
  const child = spawn(appBin, [], {
    detached: true,
    stdio: 'ignore',
    env: {
      ...process.env,
      AGY_PET_FOLLOW_SIDECAR: '1'
    }
  });
  child.unref();
  if (child.pid) {
    try { writeFileSync(PID_FILE, `${child.pid}\n`, 'utf8'); } catch {}
  }
  return { running: true, pid: child.pid };
}

function stopPetProcessSync() {
  spawningUntil = 0;
  const pid = getRunningPid();
  if (pid) {
    try { process.kill(pid, 'SIGTERM'); } catch {}
    try { rmSync(PID_FILE, { force: true }); } catch {}
  }
  clearPendingCmds();
}

function stopPetProcess() {
  spawningUntil = 0;
  const pid = getRunningPid();
  if (!pid) {
    clearPendingCmds();
    return { running: false };
  }
  try { sendPetCmd({ action: 'quit' }); } catch {}
  setTimeout(() => {
    try { process.kill(pid, 'SIGTERM'); } catch {}
    try { rmSync(PID_FILE, { force: true }); } catch {}
    clearPendingCmds();
  }, 250);
  return { running: false };
}

function scanPets() {
  mkdirSync(PETS_DIR, { recursive: true });
  const entries = [];
  for (const name of readdirSync(PETS_DIR)) {
    if (name.startsWith('.')) continue;
    const dir = join(PETS_DIR, name);
    try {
      if (!statSync(dir).isDirectory()) continue;
    } catch { continue; }

    const manifestPath = join(dir, 'pet.json');
    if (!existsSync(manifestPath)) continue;
    let manifest;
    try {
      manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
    } catch { continue; }

    const relSheet = String(manifest.spritesheetPath || 'spritesheet.webp');
    let realDir = '';
    try { realDir = realpathSync(dir); } catch { continue; }
    const resolveSafeSheet = (rel) => {
      try {
        const candidate = resolve(dir, rel);
        if (!existsSync(candidate)) return null;
        const real = realpathSync(candidate);
        const ext = extname(real).toLowerCase();
        if ((ext === '.webp' || ext === '.png') && real.startsWith(realDir + sep)) {
          return real;
        }
      } catch {}
      return null;
    };
    const sheetPath =
      resolveSafeSheet(relSheet) ||
      resolveSafeSheet('spritesheet.webp') ||
      resolveSafeSheet('spritesheet.png');
    if (!sheetPath) continue;

    entries.push({
      id: manifest.id || name,
      folder: name,
      displayName: manifest.displayName || manifest.id || name,
      description: manifest.description || '',
      version: manifest.spriteVersionNumber || 2,
      sheetPath
    });
  }
  return entries.sort((a, b) => a.displayName.localeCompare(b.displayName, 'zh-CN'));
}

function findPreloadJs() {
  const candidates = [
    process.env.ANTIGRAVITY_APP_DATA_DIR && join(process.env.ANTIGRAVITY_APP_DATA_DIR, 'lib', 'node_modules', 'sidecar_sdk', 'preload.js'),
    join(homedir(), '.gemini', 'antigravity', 'lib', 'node_modules', 'sidecar_sdk', 'preload.js')
  ].filter(Boolean);
  for (const p of candidates) {
    if (existsSync(p)) {
      try { return readFileSync(p, 'utf8'); } catch {}
    }
  }
  return '';
}

function readJsonBody(req, maxBytes = 65536) {
  return new Promise((resolvePromise, reject) => {
    const chunks = [];
    let total = 0;
    req.on('data', chunk => {
      total += chunk.length;
      if (total > maxBytes) {
        reject(new Error('Body too large'));
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on('end', () => {
      const raw = Buffer.concat(chunks).toString('utf8').trim();
      if (!raw) { resolvePromise({}); return; }
      try { resolvePromise(JSON.parse(raw)); }
      catch { reject(new Error('Invalid JSON')); }
    });
    req.on('error', reject);
  });
}

function renderHtml() {
  return `<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Agy Pet</title>
  <script src="/preload.js"></script>
  <style>
    :root {
      color-scheme: light dark;
      --bg: #f6f7f9;
      --surface: #ffffff;
      --surface-subtle: #f1f3f6;
      --surface-hover: #eceff4;
      --border: rgba(15, 23, 42, 0.08);
      --border-strong: rgba(15, 23, 42, 0.14);
      --ink: #111318;
      --ink-secondary: #525866;
      --ink-muted: #868c98;
      --accent: #18181b;
      --accent-hover: #27272a;
      --accent-ink: #ffffff;
      --emerald: #10b981;
      --emerald-bg: rgba(16, 185, 129, 0.12);
      --danger: #e11d48;
      --danger-bg: rgba(225, 29, 72, 0.08);
      --danger-border: rgba(225, 29, 72, 0.22);
      --stage-bg: radial-gradient(circle at 50% 35%, rgba(15, 23, 42, 0.045) 0%, rgba(15, 23, 42, 0.015) 70%);
      --stage-dot: rgba(15, 23, 42, 0.07);
      --shadow-sm: 0 1px 2px rgba(15, 23, 42, 0.04);
      --shadow-card: 0 1px 3px rgba(15, 23, 42, 0.04), 0 4px 12px rgba(15, 23, 42, 0.02);
      --switch-off: rgba(15, 23, 42, 0.14);
      --track-bg: rgba(15, 23, 42, 0.1);
    }

    @media (prefers-color-scheme: dark) {
      :root {
        --bg: #0f1116;
        --surface: #161922;
        --surface-subtle: #1d212c;
        --surface-hover: #242937;
        --border: rgba(255, 255, 255, 0.08);
        --border-strong: rgba(255, 255, 255, 0.16);
        --ink: #f3f4f6;
        --ink-secondary: #a1a7b3;
        --ink-muted: #6f7685;
        --accent: #f4f4f5;
        --accent-hover: #e4e4e7;
        --accent-ink: #111318;
        --emerald: #34d399;
        --emerald-bg: rgba(52, 211, 153, 0.14);
        --danger: #fb7185;
        --danger-bg: rgba(251, 113, 133, 0.12);
        --danger-border: rgba(251, 113, 133, 0.28);
        --stage-bg: radial-gradient(circle at 50% 35%, rgba(255, 255, 255, 0.06) 0%, rgba(255, 255, 255, 0.015) 70%);
        --stage-dot: rgba(255, 255, 255, 0.08);
        --shadow-sm: 0 1px 2px rgba(0, 0, 0, 0.25);
        --shadow-card: 0 2px 8px rgba(0, 0, 0, 0.22);
        --switch-off: rgba(255, 255, 255, 0.18);
        --track-bg: rgba(255, 255, 255, 0.14);
      }
    }

    * { box-sizing: border-box; }
    html, body { height: 100%; }
    body {
      margin: 0;
      padding: 18px 20px 36px;
      background: var(--background, var(--bg));
      color: var(--foreground, var(--ink));
      font: 13px/1.5 -apple-system, BlinkMacSystemFont, "SF Pro Text", "PingFang SC", "Segoe UI", sans-serif;
      -webkit-font-smoothing: antialiased;
    }

    .page {
      max-width: 720px;
      margin: 0 auto;
      display: flex;
      flex-direction: column;
      gap: 18px;
    }

    /* Hero Companion Stage */
    .hero {
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 16px;
      box-shadow: var(--shadow-card);
      overflow: hidden;
    }
    .hero-main {
      display: flex;
      align-items: center;
      gap: 16px;
      padding: 16px 18px;
    }
    .stage {
      position: relative;
      width: 84px;
      height: 88px;
      flex-shrink: 0;
      border-radius: 14px;
      border: 1px solid var(--border);
      background-color: var(--surface-subtle);
      background-image:
        radial-gradient(var(--stage-dot) 1px, transparent 1px),
        var(--stage-bg);
      background-size: 10px 10px, 100% 100%;
      display: flex;
      align-items: center;
      justify-content: center;
      overflow: hidden;
    }
    .stage-sprite {
      width: 74px;
      height: 80px;
      background-repeat: no-repeat;
      background-size: 800% auto;
      background-position: 0 0;
      transition: transform 0.2s ease;
    }
    .stage-empty {
      color: var(--ink-muted);
      opacity: 0.6;
    }
    .hero-info {
      flex: 1;
      min-width: 0;
    }
    .hero-top {
      display: flex;
      align-items: center;
      gap: 8px;
      flex-wrap: wrap;
    }
    .hero-title {
      margin: 0;
      font-size: 16px;
      font-weight: 650;
      letter-spacing: -0.015em;
    }
    .status-pill {
      display: inline-flex;
      align-items: center;
      gap: 5px;
      padding: 2px 8px;
      border-radius: 999px;
      font-size: 11px;
      font-weight: 500;
      color: var(--ink-secondary);
      background: var(--surface-subtle);
    }
    .status-pill.live {
      color: var(--emerald);
      background: var(--emerald-bg);
    }
    .status-dot {
      width: 6px;
      height: 6px;
      border-radius: 50%;
      background: currentColor;
    }
    .status-pill.live .status-dot {
      box-shadow: 0 0 0 3px var(--emerald-bg);
    }
    .hero-desc {
      margin: 4px 0 0;
      font-size: 12px;
      color: var(--ink-secondary);
      display: -webkit-box;
      -webkit-line-clamp: 2;
      -webkit-box-orient: vertical;
      overflow: hidden;
    }
    .hero-actions {
      display: flex;
      align-items: center;
      gap: 8px;
      flex-shrink: 0;
    }

    /* Integrated Animation Preview Strip */
    .preview-bar {
      display: flex;
      align-items: center;
      gap: 6px;
      padding: 10px 18px;
      border-top: 1px solid var(--border);
      background: var(--surface-subtle);
      overflow-x: auto;
    }
    .preview-label {
      font-size: 11px;
      font-weight: 500;
      color: var(--ink-muted);
      margin-right: 4px;
      white-space: nowrap;
    }
    .chip {
      appearance: none;
      border: 1px solid transparent;
      background: var(--surface);
      color: var(--ink-secondary);
      padding: 4px 10px;
      border-radius: 999px;
      font-size: 11.5px;
      font-weight: 500;
      cursor: pointer;
      white-space: nowrap;
      box-shadow: var(--shadow-sm);
      transition: all 0.15s ease;
    }
    .chip:hover {
      color: var(--ink);
      border-color: var(--border-strong);
      transform: translateY(-0.5px);
    }
    .chip.active {
      background: var(--accent);
      color: var(--accent-ink);
      border-color: var(--accent);
    }

    /* Section Header */
    .section {
      display: flex;
      flex-direction: column;
      gap: 10px;
    }
    .section-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 0 2px;
    }
    .section-title-group {
      display: flex;
      align-items: baseline;
      gap: 8px;
    }
    .section-title {
      margin: 0;
      font-size: 13px;
      font-weight: 600;
      letter-spacing: -0.01em;
    }
    .count-tag {
      font-size: 11.5px;
      color: var(--ink-muted);
      font-variant-numeric: tabular-nums;
    }

    /* Buttons */
    .btn {
      appearance: none;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 6px;
      height: 32px;
      padding: 0 12px;
      border-radius: 9px;
      border: 1px solid var(--border-strong);
      background: var(--surface);
      color: var(--ink);
      font-size: 12px;
      font-weight: 500;
      cursor: pointer;
      box-shadow: var(--shadow-sm);
      transition: all 0.15s ease;
    }
    .btn:hover { background: var(--surface-hover); }
    .btn:active { transform: scale(0.98); }
    .btn.primary {
      background: var(--accent);
      border-color: var(--accent);
      color: var(--accent-ink);
    }
    .btn.primary:hover { background: var(--accent-hover); }
    .btn.danger {
      color: var(--danger);
      background: var(--danger-bg);
      border-color: var(--danger-border);
      box-shadow: none;
    }
    .btn.danger:hover {
      background: rgba(225, 29, 72, 0.14);
    }
    .btn.sm {
      height: 28px;
      padding: 0 10px;
      font-size: 11.5px;
      border-radius: 8px;
    }
    .btn.icon-only {
      width: 28px;
      padding: 0;
    }
    .btn svg {
      width: 14px;
      height: 14px;
      flex-shrink: 0;
    }
    .actions {
      display: flex;
      align-items: center;
      gap: 6px;
    }

    /* Pet Gallery */
    .gallery-card {
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 14px;
      padding: 14px;
      box-shadow: var(--shadow-card);
    }
    .pet-grid {
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(156px, 1fr));
      gap: 10px;
    }
    .pet-card {
      position: relative;
      border: 1px solid var(--border);
      border-radius: 12px;
      padding: 12px 10px 11px;
      background: var(--surface);
      cursor: pointer;
      display: flex;
      flex-direction: column;
      align-items: center;
      text-align: center;
      gap: 8px;
      transition: border-color 0.16s ease, box-shadow 0.16s ease, transform 0.16s ease;
    }
    .pet-card:hover {
      border-color: var(--border-strong);
      transform: translateY(-1px);
      box-shadow: var(--shadow-card);
    }
    .pet-card.active {
      border-color: var(--accent);
      box-shadow: 0 0 0 1px var(--accent);
    }
    .pet-badge {
      position: absolute;
      top: 8px;
      right: 8px;
      font-size: 10px;
      font-weight: 600;
      padding: 1px 6px;
      border-radius: 999px;
      background: var(--accent);
      color: var(--accent-ink);
    }
    .pet-thumb-wrap {
      width: 72px;
      height: 76px;
      border-radius: 10px;
      background: var(--stage-bg);
      display: flex;
      align-items: center;
      justify-content: center;
    }
    .pet-thumb {
      width: 66px;
      height: 72px;
      background-repeat: no-repeat;
      background-size: 800% auto;
      background-position: 0 0;
    }
    .pet-name {
      font-size: 12.5px;
      font-weight: 600;
      color: var(--ink);
      line-height: 1.3;
    }
    .pet-desc {
      font-size: 11px;
      color: var(--ink-muted);
      line-height: 1.4;
      display: -webkit-box;
      -webkit-line-clamp: 2;
      -webkit-box-orient: vertical;
      overflow: hidden;
    }
    .dir-foot {
      margin-top: 12px;
      padding-top: 10px;
      border-top: 1px solid var(--border);
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      font-size: 11px;
      color: var(--ink-muted);
    }
    .dir-path {
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .empty {
      padding: 28px 16px;
      text-align: center;
      border-radius: 10px;
      background: var(--surface-subtle);
      color: var(--ink-secondary);
    }
    .empty-title {
      font-weight: 600;
      font-size: 13px;
      color: var(--ink);
      margin-bottom: 4px;
    }
    .empty-sub {
      font-size: 11.5px;
      color: var(--ink-muted);
      line-height: 1.6;
    }
    .empty code {
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 11px;
      padding: 1px 5px;
      border-radius: 4px;
      background: var(--surface);
      border: 1px solid var(--border);
    }

    /* Settings List Card */
    .settings-card {
      background: var(--surface);
      border: 1px solid var(--border);
      border-radius: 14px;
      padding: 4px 16px;
      box-shadow: var(--shadow-card);
    }
    .setting-row {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 16px;
      padding: 12px 0;
    }
    .setting-row + .setting-row {
      border-top: 1px solid var(--border);
    }
    .setting-label {
      font-size: 12.5px;
      font-weight: 550;
      color: var(--ink);
    }
    .setting-sub {
      font-size: 11.5px;
      color: var(--ink-muted);
      margin-top: 2px;
    }

    /* Custom Refined Range Slider */
    .slider-group {
      display: flex;
      align-items: center;
      gap: 10px;
    }
    input[type="range"] {
      -webkit-appearance: none;
      appearance: none;
      width: 124px;
      height: 4px;
      border-radius: 999px;
      background: var(--track-bg);
      outline: none;
      cursor: pointer;
    }
    input[type="range"]::-webkit-slider-thumb {
      -webkit-appearance: none;
      appearance: none;
      width: 15px;
      height: 15px;
      border-radius: 50%;
      background: var(--accent);
      border: 2px solid var(--surface);
      box-shadow: 0 1px 4px rgba(0, 0, 0, 0.22);
      cursor: pointer;
      transition: transform 0.12s ease;
    }
    input[type="range"]::-webkit-slider-thumb:hover {
      transform: scale(1.12);
    }
    .slider-val {
      font-variant-numeric: tabular-nums;
      font-size: 12px;
      font-weight: 500;
      color: var(--ink-secondary);
      min-width: 38px;
      text-align: right;
    }

    /* Refined Tactile Switch */
    .switch {
      position: relative;
      width: 36px;
      height: 20px;
      appearance: none;
      -webkit-appearance: none;
      background: var(--switch-off);
      border-radius: 999px;
      cursor: pointer;
      flex-shrink: 0;
      transition: background 0.18s ease;
    }
    .switch::after {
      content: "";
      position: absolute;
      top: 2px;
      left: 2px;
      width: 16px;
      height: 16px;
      border-radius: 50%;
      background: #ffffff;
      box-shadow: 0 1px 2px rgba(0, 0, 0, 0.2);
      transition: transform 0.18s cubic-bezier(0.22, 1, 0.36, 1);
    }
    .switch:checked {
      background: var(--accent);
    }
    .switch:checked::after {
      transform: translateX(16px);
      background: var(--accent-ink);
    }

    /* Floating Toast */
    .toast {
      position: fixed;
      bottom: 16px;
      left: 50%;
      transform: translateX(-50%) translateY(12px);
      padding: 7px 14px;
      border-radius: 999px;
      background: #18181b;
      color: #f4f4f5;
      font-size: 12px;
      font-weight: 500;
      box-shadow: 0 6px 20px rgba(0, 0, 0, 0.22);
      opacity: 0;
      pointer-events: none;
      transition: opacity 0.2s ease, transform 0.2s ease;
      z-index: 100;
      white-space: nowrap;
    }
    .toast.show {
      opacity: 1;
      transform: translateX(-50%) translateY(0);
    }
    .toast.error {
      background: #be123c;
      color: #fff;
    }
  </style>
</head>
<body>
  <div class="page">
    <!-- Active Companion Hero -->
    <section class="hero">
      <div class="hero-main">
        <div class="stage">
          <div id="stageSprite" class="stage-sprite" style="display:none;"></div>
          <svg id="stageEmpty" class="stage-empty" width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="9"/><path d="M9 10h.01M15 10h.01M9.5 15a3.5 3.5 0 0 0 5 0"/>
          </svg>
        </div>
        <div class="hero-info">
          <div class="hero-top">
            <h1 id="heroName" class="hero-title">Agy Pet</h1>
            <span id="statusBadge" class="status-pill"><span class="status-dot"></span><span id="statusText">检测中</span></span>
          </div>
          <p id="heroDesc" class="hero-desc">选择或导入一只桌宠，实时联动 Antigravity 的思考、编辑、运行与完成状态。</p>
        </div>
        <div class="hero-actions">
          <button id="toggleRunBtn" class="btn primary">启动桌宠</button>
        </div>
      </div>
      <div class="preview-bar">
        <span class="preview-label">动作预览</span>
        <button class="chip" data-preview="idle" data-row="0" data-label="">待机</button>
        <button class="chip" data-preview="wave" data-row="3" data-label="嗨~">招手</button>
        <button class="chip" data-preview="waiting" data-row="6" data-label="思考中...">思考</button>
        <button class="chip" data-preview="running" data-row="7" data-label="干活中...">干活</button>
        <button class="chip" data-preview="review" data-row="8" data-label="查阅资料">查阅</button>
        <button class="chip" data-preview="jump" data-row="4" data-label="完成啦!">欢呼</button>
        <button class="chip" data-preview="failed" data-row="5" data-label="出错啦!">报错</button>
      </div>
    </section>

    <!-- Pet Library -->
    <section class="section">
      <div class="section-head">
        <div class="section-title-group">
          <h2 class="section-title">宠物库</h2>
          <span id="petCountText" class="count-tag">0 只</span>
        </div>
        <div class="actions">
          <button id="importBtn" class="btn sm primary">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14M5 12h14"/></svg>
            导入宠物
          </button>
          <button id="openDirBtn" class="btn sm">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>
            打开目录
          </button>
          <button id="refreshBtn" class="btn sm icon-only" title="刷新宠物列表">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-2.64-6.36L21 8"/><path d="M21 3v5h-5"/></svg>
          </button>
        </div>
      </div>

      <div class="gallery-card">
        <div id="petContainer"></div>
        <div class="dir-foot">
          <span id="petsDirText" class="dir-path">~/.antigravity/pets</span>
          <span>兼容 Codex 宠物包格式</span>
        </div>
      </div>
    </section>

    <!-- Appearance & Behavior -->
    <section class="section">
      <div class="section-head">
        <div class="section-title-group">
          <h2 class="section-title">外观与行为</h2>
        </div>
      </div>

      <div class="settings-card">
        <div class="setting-row">
          <div>
            <div class="setting-label">显示大小</div>
            <div class="setting-sub">实时缩放桌面悬浮窗比例</div>
          </div>
          <div class="slider-group">
            <input id="scaleRange" type="range" min="0.4" max="1.2" step="0.05" value="0.75" />
            <span id="scaleVal" class="slider-val">0.75x</span>
          </div>
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-label">窗口透明度</div>
            <div class="setting-sub">调低透明度可减少对代码区的遮挡</div>
          </div>
          <div class="slider-group">
            <input id="opacityRange" type="range" min="0.3" max="1" step="0.05" value="1" />
            <span id="opacityVal" class="slider-val">100%</span>
          </div>
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-label">空闲时桌面巡逻</div>
            <div class="setting-sub">默认原地安静待机，开启后空闲时会在桌面走动</div>
          </div>
          <input id="patrolToggle" class="switch" type="checkbox" />
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-label">眼神跟随鼠标</div>
            <div class="setting-sub">待机时根据指针方向切换视线（需 v2 精灵图）</div>
          </div>
          <input id="lookToggle" class="switch" type="checkbox" />
        </div>
        <div class="setting-row">
          <div>
            <div class="setting-label">显示状态气泡</div>
            <div class="setting-sub">在宠物头顶提示思考、干活、完成与报错</div>
          </div>
          <input id="bubbleToggle" class="switch" type="checkbox" />
        </div>
      </div>
    </section>
  </div>

  <div id="toast" class="toast"></div>

  <script>
    (function () {
      const injected =
        typeof window.__ANTIGRAVITY_SIDECAR_CONFIG__ === 'object' &&
        window.__ANTIGRAVITY_SIDECAR_CONFIG__ !== null
          ? window.__ANTIGRAVITY_SIDECAR_CONFIG__
          : null;
      const rawSearch =
        typeof window.__ANTIGRAVITY_SIDECAR_SEARCH__ === 'string' &&
        window.__ANTIGRAVITY_SIDECAR_SEARCH__
          ? window.__ANTIGRAVITY_SIDECAR_SEARCH__
          : location.search || '';
      const search = rawSearch && !rawSearch.startsWith('?') ? '?' + rawSearch : rawSearch;
      const params = new URLSearchParams(search);
      const token =
        (injected && typeof injected.token === 'string' ? injected.token : '') ||
        params.get('token') ||
        '';
      const headers = (json) => {
        const h = {};
        if (json) h['Content-Type'] = 'application/json';
        if (token) h['x-sidecar-token'] = token;
        return h;
      };
      const apiUrl = (p) => p + (token ? (p.includes('?') ? '&' : '?') + 'token=' + encodeURIComponent(token) : '');

      let currentState = null;
      let toastTimer = null;
      let stageRow = 0;
      let stageCol = 0;
      let stageRowsTotal = 11;

      function showToast(msg, isErr) {
        const el = document.getElementById('toast');
        if (!msg) { el.classList.remove('show'); return; }
        el.textContent = msg;
        el.className = 'toast show' + (isErr ? ' error' : '');
        clearTimeout(toastTimer);
        toastTimer = setTimeout(() => { el.classList.remove('show'); }, 2800);
      }

      async function api(path, method = 'GET', body) {
        const fetchImpl = (window.sidecar && typeof window.sidecar.fetch === 'function')
          ? window.sidecar.fetch
          : fetch;
        const res = await fetchImpl(apiUrl(path), {
          method,
          headers: headers(body !== undefined),
          body: body !== undefined ? JSON.stringify(body) : undefined
        });
        const data = await res.json().catch(() => ({}));
        if (!res.ok) throw new Error(data.error || ('HTTP ' + res.status));
        return data;
      }

      function updateSliderFill(el) {
        const min = Number(el.min);
        const max = Number(el.max);
        const val = Number(el.value);
        const pct = ((val - min) / (max - min)) * 100;
        el.style.background = 'linear-gradient(to right, var(--accent) 0%, var(--accent) ' + pct + '%, var(--track-bg) ' + pct + '%, var(--track-bg) 100%)';
      }

      // Subtle live idle animation in the Hero Stage
      setInterval(() => {
        const sprite = document.getElementById('stageSprite');
        if (!sprite || sprite.style.display === 'none') return;
        const maxCols = stageRow === 3 ? 4 : (stageRow === 4 ? 5 : 6);
        stageCol = (stageCol + 1) % maxCols;
        const xPct = (stageCol / 7) * 100;
        const yPct = stageRowsTotal > 1 ? (stageRow / (stageRowsTotal - 1)) * 100 : 0;
        sprite.style.backgroundPosition = xPct + '% ' + yPct + '%';
      }, 150);

      function render(data) {
        currentState = data;
        const cfg = data.config || {};
        const activePet = data.pets.find(p => p.id === cfg.selectedPetId) || data.pets[0] || null;

        // Hero section
        const badge = document.getElementById('statusBadge');
        const statusText = document.getElementById('statusText');
        const runBtn = document.getElementById('toggleRunBtn');
        const heroName = document.getElementById('heroName');
        const heroDesc = document.getElementById('heroDesc');
        const stageSprite = document.getElementById('stageSprite');
        const stageEmpty = document.getElementById('stageEmpty');

        badge.className = 'status-pill' + (data.running ? ' live' : '');
        statusText.textContent = data.running ? '运行中' : '未启动';
        runBtn.innerHTML = data.running
          ? '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="6" width="12" height="12" rx="2"/></svg>关闭桌宠'
          : '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="6 4 20 12 6 20 6 4"/></svg>启动桌宠';
        runBtn.className = 'btn ' + (data.running ? 'danger' : 'primary');

        if (activePet) {
          heroName.textContent = activePet.displayName;
          heroDesc.textContent = activePet.description || ('ID: ' + activePet.id);
          stageRowsTotal = activePet.version === 1 ? 9 : 11;
          const sheetUrl = 'url("' + apiUrl('/api/pet-sheet/' + encodeURIComponent(activePet.id)) + '")';
          if (stageSprite.dataset.petId !== activePet.id) {
            stageSprite.dataset.petId = activePet.id;
            stageSprite.style.backgroundImage = sheetUrl;
            stageCol = 0;
          }
          stageSprite.style.display = 'block';
          stageEmpty.style.display = 'none';
        } else {
          heroName.textContent = 'Agy Pet';
          heroDesc.textContent = '点击下方「导入宠物」添加任意 Codex 格式桌宠包即可开始。';
          stageSprite.style.display = 'none';
          stageEmpty.style.display = 'block';
        }

        // Pet dir & count
        document.getElementById('petsDirText').textContent = data.petsDir;
        document.getElementById('petCountText').textContent = data.pets.length + ' 只';

        // Controls
        const scaleEl = document.getElementById('scaleRange');
        const opacityEl = document.getElementById('opacityRange');
        scaleEl.value = cfg.scale ?? 0.75;
        document.getElementById('scaleVal').textContent = Number(cfg.scale ?? 0.75).toFixed(2) + 'x';
        updateSliderFill(scaleEl);

        opacityEl.value = cfg.opacity ?? 1;
        document.getElementById('opacityVal').textContent = Math.round((cfg.opacity ?? 1) * 100) + '%';
        updateSliderFill(opacityEl);

        document.getElementById('patrolToggle').checked = Boolean(cfg.autoPatrol);
        document.getElementById('lookToggle').checked = cfg.mouseLook !== false;
        document.getElementById('bubbleToggle').checked = cfg.showBubble !== false;

        // Gallery
        const container = document.getElementById('petContainer');
        if (!data.pets.length) {
          container.innerHTML = '<div class="empty"><div class="empty-title">还没有导入桌宠</div><div class="empty-sub">点击右上角「导入宠物」，或将包含 <code>pet.json</code> 与 <code>spritesheet.webp</code> 的文件夹放入 <code>~/.antigravity/pets/</code></div></div>';
          return;
        }
        container.innerHTML = '';
        const grid = document.createElement('div');
        grid.className = 'pet-grid';
        for (const pet of data.pets) {
          const isSelected = activePet && activePet.id === pet.id;
          const card = document.createElement('div');
          card.className = 'pet-card' + (isSelected ? ' active' : '');
          if (isSelected) {
            const badgeEl = document.createElement('span');
            badgeEl.className = 'pet-badge';
            badgeEl.textContent = '使用中';
            card.appendChild(badgeEl);
          }
          const thumbWrap = document.createElement('div');
          thumbWrap.className = 'pet-thumb-wrap';
          const thumb = document.createElement('div');
          thumb.className = 'pet-thumb';
          thumb.style.backgroundImage = 'url("' + apiUrl('/api/pet-sheet/' + encodeURIComponent(pet.id)) + '")';
          thumbWrap.appendChild(thumb);

          const name = document.createElement('div');
          name.className = 'pet-name';
          name.textContent = pet.displayName;
          const desc = document.createElement('div');
          desc.className = 'pet-desc';
          desc.textContent = pet.description || pet.id;

          card.append(thumbWrap, name, desc);
          card.addEventListener('click', async () => {
            try {
              await api('/api/pet/switch', 'POST', { petId: pet.id });
              showToast('已切换为 ' + pet.displayName);
              await refresh();
            } catch (e) { showToast(e.message, true); }
          });
          grid.appendChild(card);
        }
        container.appendChild(grid);
      }

      async function refresh() {
        try {
          const data = await api('/api/state');
          render(data);
        } catch (e) {
          showToast('连接失败：' + e.message, true);
        }
      }

      async function patchSettings(patch) {
        try {
          await api('/api/settings', 'POST', patch);
          await refresh();
        } catch (e) { showToast(e.message, true); }
      }

      document.getElementById('toggleRunBtn').addEventListener('click', async () => {
        try {
          if (currentState?.running) {
            await api('/api/pet/stop', 'POST', {});
            showToast('已关闭桌宠');
          } else {
            const res = await api('/api/pet/start', 'POST', {});
            if (res.error || !res.running) {
              showToast('启动失败：' + (res.error || '未知错误'), true);
            } else {
              showToast('桌宠已启动');
            }
          }
          setTimeout(refresh, 350);
        } catch (e) { showToast(e.message, true); }
      });

      document.getElementById('openDirBtn').addEventListener('click', async () => {
        try { await api('/api/pets/open-dir', 'POST', {}); } catch (e) { showToast(e.message, true); }
      });

      document.getElementById('importBtn').addEventListener('click', async () => {
        try {
          showToast('请在弹出的窗口选择宠物文件夹…');
          const res = await api('/api/pets/import-folder', 'POST', {});
          if (res.cancelled) { showToast(''); return; }
          showToast('已导入：' + res.imported);
          await refresh();
        } catch (e) { showToast(e.message, true); }
      });

      document.getElementById('refreshBtn').addEventListener('click', async () => {
        await api('/api/pet/reload', 'POST', {}).catch(() => {});
        await refresh();
        showToast('已刷新宠物列表');
      });

      const scaleRange = document.getElementById('scaleRange');
      scaleRange.addEventListener('input', (e) => {
        document.getElementById('scaleVal').textContent = Number(e.target.value).toFixed(2) + 'x';
        updateSliderFill(e.target);
      });
      scaleRange.addEventListener('change', (e) => {
        patchSettings({ scale: Number(e.target.value) });
      });

      const opacityRange = document.getElementById('opacityRange');
      opacityRange.addEventListener('input', (e) => {
        document.getElementById('opacityVal').textContent = Math.round(Number(e.target.value) * 100) + '%';
        updateSliderFill(e.target);
      });
      opacityRange.addEventListener('change', (e) => {
        patchSettings({ opacity: Number(e.target.value) });
      });

      document.getElementById('patrolToggle').addEventListener('change', (e) => {
        patchSettings({ autoPatrol: e.target.checked });
      });
      document.getElementById('lookToggle').addEventListener('change', (e) => {
        patchSettings({ mouseLook: e.target.checked });
      });
      document.getElementById('bubbleToggle').addEventListener('change', (e) => {
        patchSettings({ showBubble: e.target.checked });
      });

      let previewTimer = null;
      const chips = document.querySelectorAll('.chip[data-preview]');
      chips.forEach((btn) => {
        btn.addEventListener('click', async () => {
          clearTimeout(previewTimer);
          chips.forEach(c => c.classList.remove('active'));
          btn.classList.add('active');
          stageRow = Number(btn.getAttribute('data-row') || 0);
          stageCol = 0;
          previewTimer = setTimeout(() => {
            btn.classList.remove('active');
            stageRow = 0;
          }, 2600);
          try {
            await api('/api/pet/preview', 'POST', {
              state: btn.getAttribute('data-preview'),
              label: btn.getAttribute('data-label') || ''
            });
          } catch (e) { showToast(e.message, true); }
        });
      });

      refresh();
      setInterval(refresh, 4000);
    })();
  </script>
</body>
</html>`;
}

const port = Number(process.env.ANTIGRAVITY_SIDECAR_WEB_PORT || 0);
const token = String(process.env.ANTIGRAVITY_SIDECAR_UI_TOKEN || '').trim();
const preloadJs = findPreloadJs();

function isAuthorized(req, url) {
  if (url.pathname === '/preload.js' || url.pathname === '/') return true;
  if (!token) {
    if (req.method !== 'GET') {
      const origin = String(req.headers.origin || '');
      if (origin && !/^https?:\/\/(127\.0\.0\.1|localhost)(:\d+)?$/i.test(origin)) {
        return false;
      }
    }
    return true;
  }
  const rawHeader = req.headers['x-sidecar-token'];
  const provided = String((Array.isArray(rawHeader) ? rawHeader[0] : rawHeader) || url.searchParams.get('token') || '');
  const a = Buffer.from(provided, 'utf8');
  const b = Buffer.from(token, 'utf8');
  if (a.length !== b.length) return false;
  return timingSafeEqual(a, b);
}

const server = createServer(async (req, res) => {
  const url = new URL(req.url || '/', `http://127.0.0.1:${port || 80}`);

  if (!isAuthorized(req, url)) {
    res.writeHead(401, { 'Content-Type': 'application/json; charset=utf-8' });
    res.end(JSON.stringify({ error: 'unauthorized' }));
    return;
  }

  try {
    if (req.method === 'GET' && url.pathname === '/preload.js') {
      res.writeHead(200, { 'Content-Type': 'application/javascript; charset=utf-8' });
      res.end(preloadJs);
      return;
    }

    if (req.method === 'GET' && url.pathname === '/') {
      res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
      res.end(renderHtml());
      return;
    }

    if (req.method === 'GET' && url.pathname === '/api/state') {
      const pets = scanPets().map(({ sheetPath, ...rest }) => rest);
      const config = loadConfig();
      res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({
        running: Boolean(getRunningPid()),
        pid: getRunningPid(),
        petsDir: PETS_DIR,
        configPath: CONFIG_FILE,
        config,
        pets
      }));
      return;
    }

    if (req.method === 'GET' && url.pathname.startsWith('/api/pet-sheet/')) {
      let petId = '';
      try {
        petId = decodeURIComponent(url.pathname.slice('/api/pet-sheet/'.length));
      } catch {
        res.writeHead(400);
        res.end('Bad request');
        return;
      }
      const pet = scanPets().find(p => p.id === petId);
      if (!pet || !existsSync(pet.sheetPath)) {
        res.writeHead(404);
        res.end('Not found');
        return;
      }
      const ext = extname(pet.sheetPath).toLowerCase();
      const mime = ext === '.png' ? 'image/png' : 'image/webp';
      res.writeHead(200, { 'Content-Type': mime, 'Cache-Control': 'no-cache' });
      res.end(readFileSync(pet.sheetPath));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/api/settings') {
      const body = await readJsonBody(req);
      const allowed = {};
      if (typeof body.scale === 'number') allowed.scale = Math.max(0.35, Math.min(1.5, body.scale));
      if (typeof body.opacity === 'number') allowed.opacity = Math.max(0.2, Math.min(1.0, body.opacity));
      if (typeof body.autoPatrol === 'boolean') allowed.autoPatrol = body.autoPatrol;
      if (typeof body.mouseLook === 'boolean') allowed.mouseLook = body.mouseLook;
      if (typeof body.showBubble === 'boolean') allowed.showBubble = body.showBubble;
      if (typeof body.enabled === 'boolean') allowed.enabled = body.enabled;
      const saved = saveConfig(allowed);
      if (getRunningPid()) sendPetCmd({ action: 'reload_config' });
      res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ ok: true, config: saved }));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/api/pet/start') {
      saveConfig({ enabled: true });
      const result = startPetProcess();
      res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ ok: true, ...result }));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/api/pet/stop') {
      saveConfig({ enabled: false });
      const result = stopPetProcess();
      res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ ok: true, ...result }));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/api/pet/reload') {
      if (getRunningPid()) sendPetCmd({ action: 'reload' });
      res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ ok: true }));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/api/pet/switch') {
      const body = await readJsonBody(req);
      if (!body.petId) throw new Error('Missing petId');
      saveConfig({ selectedPetId: String(body.petId), enabled: true });
      if (!getRunningPid()) {
        startPetProcess();
      } else {
        sendPetCmd({ action: 'switch', petId: String(body.petId) });
      }
      res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ ok: true }));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/api/pet/preview') {
      const body = await readJsonBody(req);
      if (!getRunningPid()) startPetProcess();
      sendPetState(String(body.state || 'wave'), String(body.label || ''));
      res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ ok: true }));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/api/pets/open-dir') {
      mkdirSync(PETS_DIR, { recursive: true });
      if (process.platform === 'darwin') {
        await execFileAsync('open', [PETS_DIR]);
      } else if (process.platform === 'win32') {
        await execFileAsync('explorer', [PETS_DIR]).catch(() => {});
      } else {
        await execFileAsync('xdg-open', [PETS_DIR]).catch(() => {});
      }
      res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ ok: true }));
      return;
    }

    if (req.method === 'POST' && url.pathname === '/api/pets/import-folder') {
      let chosen = '';
      try {
        if (process.platform === 'darwin') {
          const { stdout } = await execFileAsync('osascript', [
            '-e',
            'POSIX path of (choose folder with prompt "选择包含 pet.json 的桌宠文件夹")'
          ]);
          chosen = stdout.trim().replace(/\/$/, '');
        } else if (process.platform === 'win32') {
          const ps = [
            '[Console]::OutputEncoding = [System.Text.Encoding]::UTF8;',
            '$OutputEncoding = [System.Text.Encoding]::UTF8;',
            'Add-Type -AssemblyName System.Windows.Forms;',
            '$d = New-Object System.Windows.Forms.FolderBrowserDialog;',
            '$d.Description = "选择包含 pet.json 的桌宠文件夹";',
            'if ($d.ShowDialog() -eq "OK") { Write-Output $d.SelectedPath }'
          ].join(' ');
          const { stdout } = await execFileAsync('powershell', ['-NoProfile', '-STA', '-Command', ps], { windowsHide: true });
          chosen = stdout.trim().replace(/[\\/]+$/, '');
        } else {
          res.writeHead(400, { 'Content-Type': 'application/json; charset=utf-8' });
          res.end(JSON.stringify({ error: '当前系统请直接点击「打开目录」手动放入宠物文件夹' }));
          return;
        }
      } catch {
        res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
        res.end(JSON.stringify({ ok: true, cancelled: true }));
        return;
      }
      if (!chosen) {
        res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
        res.end(JSON.stringify({ ok: true, cancelled: true }));
        return;
      }
      const manifestPath = join(chosen, 'pet.json');
      if (!existsSync(manifestPath)) {
        res.writeHead(400, { 'Content-Type': 'application/json; charset=utf-8' });
        res.end(JSON.stringify({ error: '所选文件夹中缺少 pet.json' }));
        return;
      }
      const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
      const rawName = String(manifest.id || basename(chosen));
      const folderName = rawName.replace(/[^a-zA-Z0-9._-]/g, '-').replace(/^\.+/, '');
      if (!folderName || folderName === '.' || folderName === '..') {
        res.writeHead(400, { 'Content-Type': 'application/json; charset=utf-8' });
        res.end(JSON.stringify({ error: '无效的宠物 ID' }));
        return;
      }
      const resolvedPetsRoot = resolve(PETS_DIR);
      const targetDir = resolve(PETS_DIR, folderName);
      if (!targetDir.startsWith(resolvedPetsRoot + sep)) {
        res.writeHead(400, { 'Content-Type': 'application/json; charset=utf-8' });
        res.end(JSON.stringify({ error: '目标目录非法' }));
        return;
      }
      if (resolve(chosen) !== targetDir) {
        cpSync(chosen, targetDir, { recursive: true, force: true });
      }
      const importedId = manifest.id || folderName;
      saveConfig({ selectedPetId: importedId });
      if (getRunningPid()) {
        sendPetCmd({ action: 'switch', petId: importedId });
      }
      res.writeHead(200, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ ok: true, imported: manifest.displayName || folderName }));
      return;
    }

    res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
    res.end('Not found');
  } catch (err) {
    if (!res.writableEnded) {
      res.writeHead(500, { 'Content-Type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ error: err?.message || 'internal error' }));
    }
  }
});

if (port > 0) {
  server.listen(port, '127.0.0.1');
} else {
  setInterval(() => {}, 60000);
}

// Auto-launch pet when Antigravity starts if user left it enabled and has pets
setTimeout(() => {
  try {
    const cfg = loadConfig();
    if (cfg.enabled !== false && scanPets().length > 0 && !getRunningPid()) {
      startPetProcess();
    }
  } catch {}
}, 800);

function shutdownAll() {
  clearInterval(heartbeatTimer);
  stopPetProcessSync();
  try { rmSync(HEARTBEAT_FILE, { force: true }); } catch {}
  server.close(() => process.exit(0));
  setTimeout(() => process.exit(0), 300);
}

for (const sig of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
  process.on(sig, shutdownAll);
}
process.on('beforeExit', () => stopPetProcessSync());

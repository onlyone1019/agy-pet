import { randomBytes } from 'node:crypto';
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = dirname(fileURLToPath(import.meta.url));
const PLUGIN_DIR = resolve(__dirname, '..');
const DATA_ROOT = join(homedir(), '.antigravity');
const PETS_DIR = join(DATA_ROOT, 'pets');
const RUN_DIR = join(DATA_ROOT, 'run');
const CMDS_DIR = join(RUN_DIR, 'cmds');
const CONFIG_FILE = join(DATA_ROOT, 'pet-config.json');
const PID_FILE = join(RUN_DIR, 'pet.pid');
const STATE_FILE = join(RUN_DIR, 'state.json');

mkdirSync(PETS_DIR, { recursive: true });
mkdirSync(CMDS_DIR, { recursive: true, mode: 0o700 });

export function resolveAppBin() {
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

function clearPendingCmds() {
  try {
    for (const name of readdirSync(CMDS_DIR)) {
      if (name.startsWith('cmd-') && name.endsWith('.json')) {
        try { rmSync(join(CMDS_DIR, name), { force: true }); } catch {}
      }
    }
  } catch {}
}

function sendCmd(obj) {
  mkdirSync(CMDS_DIR, { recursive: true, mode: 0o700 });
  const name = `cmd-${Date.now()}-${randomBytes(4).toString('hex')}.json`;
  const tmp = join(CMDS_DIR, `.${name}.tmp`);
  const target = join(CMDS_DIR, name);
  writeFileSync(tmp, JSON.stringify(obj) + '\n', 'utf8');
  renameSync(tmp, target);
}

const isMain = process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isMain) {
  const [cmd = 'status', arg1, arg2] = process.argv.slice(2);

  if (cmd === 'start') {
    const pid = getRunningPid();
    if (pid) {
      sendCmd({ action: 'show' });
      console.log(`Agy Pet is already running (PID ${pid}).`);
    } else {
      const bin = resolveAppBin();
      if (!bin) {
        console.error('Agy Pet binary not found for this platform. Run: cd tauri-pet && cargo build --release');
        process.exit(1);
      }
      clearPendingCmds();
      const child = spawn(bin, [], { detached: true, stdio: 'ignore' });
      child.unref();
      console.log(`Started Agy Pet (PID ${child.pid}).`);
    }
  } else if (cmd === 'stop') {
    const pid = getRunningPid();
    if (!pid) {
      console.log('Agy Pet is not running.');
    } else {
      try { sendCmd({ action: 'quit' }); } catch {}
      setTimeout(() => {
        try { process.kill(pid, 'SIGTERM'); } catch {}
        try { rmSync(PID_FILE, { force: true }); } catch {}
        clearPendingCmds();
      }, 250);
      console.log('Stopped Agy Pet.');
    }
  } else if (cmd === 'status') {
    const pid = getRunningPid();
    console.log(pid ? `Running (PID ${pid})` : 'Not running');
    if (existsSync(CONFIG_FILE)) console.log('Config:', readFileSync(CONFIG_FILE, 'utf8').trim());
  } else if (cmd === 'list') {
    console.log(`Pets in ${PETS_DIR}:`);
    let found = 0;
    for (const name of readdirSync(PETS_DIR)) {
      const dir = join(PETS_DIR, name);
      if (!statSync(dir).isDirectory()) continue;
      const mp = join(dir, 'pet.json');
      if (!existsSync(mp)) continue;
      try {
        const m = JSON.parse(readFileSync(mp, 'utf8'));
        console.log(`  - ${m.displayName || m.id || name} (${m.id || name}) [${dir}]`);
        found++;
      } catch {}
    }
    if (!found) console.log('  (empty)');
  } else if (cmd === 'switch' && arg1) {
    sendCmd({ action: 'switch', petId: arg1 });
    console.log('Switched pet to:', arg1);
  } else if (cmd === 'show' || cmd === 'hide' || cmd === 'reload') {
    sendCmd({ action: cmd });
    console.log('Sent action:', cmd);
  } else if (cmd === 'state' && arg1) {
    const tmp = join(RUN_DIR, `.state.${process.pid}.${randomBytes(4).toString('hex')}.tmp`);
    writeFileSync(tmp, JSON.stringify({ state: arg1, label: arg2 || '', detail: arg2 || '', ts: Math.floor(Date.now() / 1000) }) + '\n', 'utf8');
    renameSync(tmp, STATE_FILE);
    console.log('Sent state:', arg1);
  } else {
    console.log('Usage: node pet-ctl.mjs {start|stop|status|list|switch <id>|show|hide|reload|state <state> [label]}');
  }
}

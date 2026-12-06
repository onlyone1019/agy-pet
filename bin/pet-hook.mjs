import { randomBytes } from 'node:crypto';
import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { basename, join } from 'node:path';

const RUN_DIR = join(homedir(), '.antigravity', 'run');
const TASKS_DIR = join(RUN_DIR, 'tasks');
try { mkdirSync(TASKS_DIR, { recursive: true, mode: 0o700 }); } catch {}

function sleepSync(ms) {
  try {
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
  } catch {}
}

function atomicWriteJson(targetPath, obj, mode) {
  const tmpPath = `${targetPath}.${process.pid}.${randomBytes(4).toString('hex')}.tmp`;
  const opts = mode ? { encoding: 'utf8', mode } : 'utf8';
  writeFileSync(tmpPath, JSON.stringify(obj) + '\n', opts);
  for (let attempt = 0; attempt < 3; attempt++) {
    try {
      renameSync(tmpPath, targetPath);
      return;
    } catch (err) {
      if (attempt === 2) {
        try { rmSync(tmpPath, { force: true }); } catch {}
        throw err;
      }
      sleepSync(15);
    }
  }
}

const event = process.argv[2] || '';
let raw = '';
try {
  raw = readFileSync(0, 'utf8');
} catch {}

let payload = {};
try {
  if (raw.trim()) payload = JSON.parse(raw);
} catch {}

function clip(str, max = 28) {
  const s = String(str || '').replace(/\s+/g, ' ').trim();
  if (!s) return '';
  return s.length > max ? s.slice(0, max) + '…' : s;
}

function describeTool(toolCall) {
  const name = String(toolCall?.name || '').toLowerCase();
  const args = toolCall?.args || {};

  if (name.includes('read_file') || name.includes('view_file')) {
    const p = args.Path || args.path || args.AbsolutePath;
    return { state: 'review', detail: p ? `正在阅读 ${basename(String(p))}` : '正在阅读文件内容' };
  }
  if (name.includes('edit_file') || name.includes('write_file') || name.includes('replace_file')) {
    const p = args.Path || args.path || args.TargetFile;
    return { state: 'running', detail: p ? `正在编辑 ${basename(String(p))}` : '正在编写代码' };
  }
  if (name.includes('apply_edits')) {
    const count = Array.isArray(args.edits) ? args.edits.length : 0;
    const first = count > 0 ? basename(String(args.edits[0]?.path || '')) : '';
    if (count === 1 && first) return { state: 'running', detail: `正在修改 ${first}` };
    return { state: 'running', detail: count > 1 ? `正在批量修改 ${count} 个文件` : '正在批量修改代码' };
  }
  if (name.includes('batch_search') || name.includes('grep') || name.includes('find_by_name')) {
    const pat = args.queries?.[0]?.pattern || args.Query || args.Pattern || args.pattern;
    return { state: 'review', detail: pat ? `正在搜索 ${clip(pat, 22)}` : '正在检索代码库' };
  }
  if (name.includes('search_web')) {
    const q = args.query || args.Query;
    return { state: 'review', detail: q ? `正在联网搜索 ${clip(q, 20)}` : '正在联网检索资料' };
  }
  if (name.includes('run_command') || name.includes('run_checks')) {
    const cmd = args.CommandLine || args.commands?.[0]?.command || args.toolSummary;
    return { state: 'running', detail: cmd ? `正在执行 ${clip(cmd, 24)}` : '正在运行终端命令' };
  }
  if (name.includes('outline') || name.includes('slices')) {
    return { state: 'review', detail: '正在分析代码结构' };
  }
  if (name.includes('subagent')) {
    const role = args.Role || args.TypeName;
    return { state: 'running', detail: role ? `正在调度子代理 · ${clip(role, 16)}` : '正在运行子代理' };
  }
  return { state: 'running', detail: name ? `正在调用 ${clip(name, 20)}` : '正在处理中…' };
}

const rawUserInput = clip(payload?.lastUserInput, 22);
const fallbackWorkspace = payload?.cwd ? basename(String(payload.cwd)) : '';
let title = rawUserInput || (fallbackWorkspace && fallbackWorkspace !== '/' ? fallbackWorkspace : 'Antigravity 对话');
let state = '';
let detail = '';

if (event === 'session_start') {
  state = 'wave';
  detail = '新对话已就绪，随时待命';
} else if (event === 'pre_invocation') {
  state = 'waiting';
  detail = '正在思考下一步方案…';
} else if (event === 'post_tool_use') {
  if (payload?.error) {
    state = 'failed';
    detail = `执行出错：${clip(payload.error, 22)}`;
  } else {
    const desc = describeTool(payload?.toolCall);
    state = desc.state;
    detail = desc.detail;
  }
} else if (event === 'stop') {
  const reason = String(payload?.terminationReason || '');
  if (reason === 'ERROR') {
    state = 'failed';
    detail = payload?.error ? `任务出错：${clip(payload.error, 20)}` : '任务执行出错';
  } else if (reason === 'USER_CANCELED') {
    state = 'idle';
    detail = '已取消当前任务';
  } else {
    state = 'jump';
    detail = '本轮任务已完成';
  }
}

if (state) {
  try {
    const nowSec = Math.floor(Date.now() / 1000);
    const convId = String(payload?.conversationId || 'default');
    const safeConvId = convId.replace(/[^a-zA-Z0-9._-]/g, '_').replace(/^\.+/, '') || 'default';
    const taskFile = join(TASKS_DIR, `${safeConvId}.json`);

    // Restore preserved real title from this conversation's own task file (lock-free, zero contention)
    if (!rawUserInput) {
      try {
        const prev = JSON.parse(readFileSync(taskFile, 'utf8'));
        if (prev?.title && prev.title !== 'Antigravity 对话') {
          title = prev.title;
        }
      } catch {}
    }

    if (event === 'stop' || state === 'idle' || state === 'jump') {
      try { rmSync(taskFile, { force: true }); } catch {}
    } else if (state === 'waiting' || state === 'running' || state === 'review') {
      atomicWriteJson(taskFile, { id: convId, state, title, detail, ts: nowSec });
    }

    atomicWriteJson(join(RUN_DIR, 'state.json'), {
      conversationId: convId,
      state,
      title,
      detail,
      label: detail,
      ts: nowSec
    });
  } catch {}
}

if (process.env.ANTIGRAVITY_LS_ADDRESS && process.env.ANTIGRAVITY_CSRF_TOKEN) {
  try {
    atomicWriteJson(join(RUN_DIR, 'ls.json'), {
      lsAddress: process.env.ANTIGRAVITY_LS_ADDRESS,
      csrfToken: process.env.ANTIGRAVITY_CSRF_TOKEN,
      projectId: process.env.ANTIGRAVITY_PROJECT_ID || ''
    }, 0o600);
  } catch {}
}

process.stdout.write('{}\n');

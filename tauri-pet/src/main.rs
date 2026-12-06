#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{LogicalSize, Manager, PhysicalPosition, State};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppConfig {
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    selected_pet_id: Option<String>,
    #[serde(default = "default_scale")]
    scale: f64,
    #[serde(default = "default_opacity")]
    opacity: f64,
    #[serde(default)]
    auto_patrol: bool,
    #[serde(default = "default_true")]
    mouse_look: bool,
    #[serde(default = "default_true")]
    show_bubble: bool,
    #[serde(default)]
    pos_x: Option<f64>,
    #[serde(default)]
    pos_y: Option<f64>,
}

fn default_true() -> bool { true }
fn default_scale() -> f64 { 0.75 }
fn default_opacity() -> f64 { 1.0 }

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            selected_pet_id: None,
            scale: 0.75,
            opacity: 1.0,
            auto_patrol: false,
            mouse_look: true,
            show_bubble: true,
            pos_x: None,
            pos_y: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PetManifest {
    #[serde(default)]
    id: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    spritesheet_path: Option<String>,
    #[serde(default)]
    sprite_version_number: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PetEntry {
    id: String,
    display_name: String,
    description: String,
    version: u32,
    sheet_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HookStatePayload {
    state: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    detail: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    ts: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ControlCommandPayload {
    action: String,
    #[serde(default)]
    pet_id: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    scale: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActiveTask {
    id: String,
    state: String,
    title: String,
    detail: String,
    #[serde(default)]
    ts: f64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LsBridgeInfo {
    ls_address: String,
    csrf_token: String,
    #[serde(default)]
    project_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PointerAndBounds {
    cursor_x: f64,
    cursor_y: f64,
    win_x: f64,
    win_y: f64,
    win_w: f64,
    win_h: f64,
    scale_factor: f64,
    mon_min_x: f64,
    mon_max_x: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    config: AppConfig,
    pets: Vec<PetEntry>,
    pets_dir: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PollResult {
    hook_state: Option<HookStatePayload>,
    commands: Vec<ControlCommandPayload>,
    config_updated: Option<AppConfig>,
    active_tasks: Option<Vec<ActiveTask>>,
}

struct IpcTracker {
    last_state_mtime: Mutex<u128>,
    last_config_mtime: Mutex<u128>,
    last_tasks_digest: Mutex<String>,
}

// MARK: - Private User Paths (~/.antigravity/)

fn home_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(p) = std::env::var("USERPROFILE") {
            return PathBuf::from(p);
        }
    }
    if let Ok(p) = std::env::var("HOME") {
        return PathBuf::from(p);
    }
    std::env::temp_dir()
}

fn data_root() -> PathBuf {
    home_dir().join(".antigravity")
}

fn pets_dir() -> PathBuf {
    data_root().join("pets")
}

fn run_dir() -> PathBuf {
    data_root().join("run")
}

fn cmds_dir() -> PathBuf {
    run_dir().join("cmds")
}

fn tasks_dir() -> PathBuf {
    run_dir().join("tasks")
}

fn ensure_private_run_dirs() {
    let rd = run_dir();
    let cd = cmds_dir();
    let td = tasks_dir();
    let _ = fs::create_dir_all(&cd);
    let _ = fs::create_dir_all(&td);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&rd, fs::Permissions::from_mode(0o700));
        let _ = fs::set_permissions(&cd, fs::Permissions::from_mode(0o700));
        let _ = fs::set_permissions(&td, fs::Permissions::from_mode(0o700));
    }
}

fn config_file() -> PathBuf {
    data_root().join("pet-config.json")
}

fn pid_file() -> PathBuf {
    run_dir().join("pet.pid")
}

fn state_file() -> PathBuf {
    run_dir().join("state.json")
}

fn ls_bridge_file() -> PathBuf {
    run_dir().join("ls.json")
}

fn sidecar_heartbeat_file() -> PathBuf {
    run_dir().join("sidecar.hb")
}

fn instance_lock_file() -> PathBuf {
    run_dir().join("pet.lock")
}

fn file_mtime_nanos(path: &PathBuf) -> u128 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn load_config() -> AppConfig {
    let p = config_file();
    if let Ok(raw) = fs::read_to_string(&p) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
            return cfg;
        }
    }
    AppConfig::default()
}

fn save_config(cfg: &AppConfig) {
    let root = data_root();
    let _ = fs::create_dir_all(&root);
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let tmp = root.join(format!(".pet-config.{}.tmp", std::process::id()));
        if fs::write(&tmp, format!("{}\n", json)).is_ok() {
            for attempt in 0..3 {
                if fs::rename(&tmp, config_file()).is_ok() {
                    return;
                }
                if attempt < 2 {
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
            let _ = fs::remove_file(&tmp);
        }
    }
}

fn resolve_safe_sheet(pet_dir: &Path, rel: &str) -> Option<PathBuf> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return None;
    }
    let canon_dir = fs::canonicalize(pet_dir).ok()?;
    let candidate = pet_dir.join(rel_path);
    let canon_sheet = fs::canonicalize(&candidate).ok()?;
    if !canon_sheet.starts_with(&canon_dir) {
        return None;
    }
    let ext = canon_sheet
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())?;
    if ext != "webp" && ext != "png" {
        return None;
    }
    Some(canon_sheet)
}

fn scan_pets() -> Vec<PetEntry> {
    let dir = pets_dir();
    let _ = fs::create_dir_all(&dir);
    let mut list = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return list;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().to_string();
        if folder_name.starts_with('.') {
            continue;
        }
        let manifest_path = path.join("pet.json");
        let Ok(raw) = fs::read_to_string(&manifest_path) else {
            continue;
        };
        let Ok(manifest) = serde_json::from_str::<PetManifest>(&raw) else {
            continue;
        };

        let rel = manifest
            .spritesheet_path
            .unwrap_or_else(|| "spritesheet.webp".to_string());
        let sheet = resolve_safe_sheet(&path, &rel)
            .or_else(|| resolve_safe_sheet(&path, "spritesheet.webp"))
            .or_else(|| resolve_safe_sheet(&path, "spritesheet.png"));
        let Some(sheet) = sheet else {
            continue;
        };

        let id = if manifest.id.is_empty() {
            folder_name.clone()
        } else {
            manifest.id
        };
        let display_name = manifest.display_name.unwrap_or_else(|| id.clone());
        list.push(PetEntry {
            id,
            display_name,
            description: manifest.description.unwrap_or_default(),
            version: manifest.sprite_version_number.unwrap_or(2),
            sheet_path: sheet.to_string_lossy().to_string(),
        });
    }

    list.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
    list
}

// MARK: - Tauri Commands

#[tauri::command]
fn get_snapshot() -> Snapshot {
    Snapshot {
        config: load_config(),
        pets: scan_pets(),
        pets_dir: pets_dir().to_string_lossy().to_string(),
    }
}

#[tauri::command]
fn read_pet_sheet(pet_id: String) -> Result<String, String> {
    let pets = scan_pets();
    let pet = pets
        .into_iter()
        .find(|p| p.id == pet_id)
        .ok_or_else(|| format!("Pet not found: {}", pet_id))?;
    let bytes = fs::read(&pet.sheet_path).map_err(|e| e.to_string())?;
    let mime = if pet.sheet_path.to_lowercase().ends_with(".png") {
        "image/png"
    } else {
        "image/webp"
    };
    Ok(format!("data:{};base64,{}", mime, STANDARD.encode(bytes)))
}

#[tauri::command]
fn poll_ipc(tracker: State<IpcTracker>) -> PollResult {
    let mut hook_state = None;
    let mut commands = Vec::new();
    let mut config_updated = None;
    let mut active_tasks = None;

    let sf = state_file();
    let sm = file_mtime_nanos(&sf);
    if sm > 0 {
        let mut last = tracker.last_state_mtime.lock().unwrap();
        if sm > *last {
            *last = sm;
            if let Ok(raw) = fs::read_to_string(&sf) {
                hook_state = serde_json::from_str::<HookStatePayload>(&raw).ok();
            }
        }
    }

    // Read per-conversation task files from ~/.antigravity/run/tasks/ (lock-free, handles concurrent hooks)
    let mut current_tasks: Vec<ActiveTask> = Vec::new();
    let now = now_secs();
    if let Ok(entries) = fs::read_dir(tasks_dir()) {
        for entry in entries.flatten() {
            let path = entry.path();
            let is_task = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| !n.starts_with('.') && n.ends_with(".json"))
                .unwrap_or(false);
            if !is_task {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(task) = serde_json::from_str::<ActiveTask>(&raw) {
                    if (now - task.ts) <= 45.0 {
                        current_tasks.push(task);
                    } else {
                        let _ = fs::remove_file(&path);
                    }
                }
            }
        }
    }
    current_tasks.sort_by(|a, b| b.ts.partial_cmp(&a.ts).unwrap_or(std::cmp::Ordering::Equal));
    current_tasks.truncate(3);
    let digest = serde_json::to_string(&current_tasks).unwrap_or_default();
    {
        let mut last = tracker.last_tasks_digest.lock().unwrap();
        if *last != digest {
            *last = digest;
            active_tasks = Some(current_tasks);
        }
    }

    let cf = config_file();
    let cm = file_mtime_nanos(&cf);
    if cm > 0 {
        let mut last = tracker.last_config_mtime.lock().unwrap();
        if cm > *last {
            *last = cm;
            config_updated = Some(load_config());
        }
    }

    // Drain queued command files in chronological order without TOCTOU race
    if let Ok(entries) = fs::read_dir(cmds_dir()) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("cmd-") && n.ends_with(".json"))
                    .unwrap_or(false)
            })
            .collect();
        files.sort();
        for f in files {
            if let Ok(raw) = fs::read_to_string(&f) {
                if let Ok(cmd) = serde_json::from_str::<ControlCommandPayload>(&raw) {
                    commands.push(cmd);
                }
            }
            let _ = fs::remove_file(&f);
        }
    }

    PollResult {
        hook_state,
        commands,
        config_updated,
        active_tasks,
    }
}

#[tauri::command]
fn get_pointer_and_bounds(window: tauri::WebviewWindow) -> Option<PointerAndBounds> {
    let cursor = window.cursor_position().ok()?;
    let pos = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    let sf = window.scale_factor().unwrap_or(1.0);
    let (mon_min_x, mon_max_x) = if let Ok(Some(mon)) = window.current_monitor() {
        let mp = mon.position();
        let ms = mon.size();
        (mp.x as f64, (mp.x + ms.width as i32) as f64)
    } else {
        (0.0, 1440.0 * sf)
    };
    Some(PointerAndBounds {
        cursor_x: cursor.x,
        cursor_y: cursor.y,
        win_x: pos.x as f64,
        win_y: pos.y as f64,
        win_w: size.width as f64,
        win_h: size.height as f64,
        scale_factor: sf,
        mon_min_x,
        mon_max_x,
    })
}

#[tauri::command]
fn set_window_pos_fast(window: tauri::WebviewWindow, x: i32, y: i32) {
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

#[tauri::command]
async fn record_native_voice() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(target_os = "macos")]
        {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let bin_dir = exe.parent().ok_or_else(|| "missing bin dir".to_string())?;
            let app_bundle = bin_dir.join("AgyPetVoice.app");
            if !app_bundle.exists() {
                return Err("VOICE_APP_MISSING".to_string());
            }
            let unique_name = format!(
                "voice-result-{}-{}.json",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            );
            let result_file = run_dir().join(unique_name);
            let _ = fs::remove_file(&result_file);

            let status = std::process::Command::new("open")
                .args([
                    "-W",
                    "-n",
                    &app_bundle.to_string_lossy(),
                    "--args",
                    &result_file.to_string_lossy(),
                ])
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err("VOICE_LAUNCH_FAILED".to_string());
            }

            let raw = fs::read_to_string(&result_file)
                .map_err(|_| "VOICE_NO_RESULT".to_string())?;
            let _ = fs::remove_file(&result_file);

            #[derive(Deserialize)]
            struct VoiceResult {
                ok: bool,
                #[serde(default)]
                text: String,
                #[serde(default)]
                error: String,
            }
            let parsed: VoiceResult =
                serde_json::from_str(&raw).map_err(|_| "VOICE_BAD_RESULT".to_string())?;
            if !parsed.ok {
                return Err(if parsed.error.is_empty() {
                    "VOICE_FAILED".to_string()
                } else {
                    parsed.error
                });
            }
            Ok(parsed.text.trim().to_string())
        }
        #[cfg(target_os = "windows")]
        {
            let ps = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Speech
$rec = New-Object System.Speech.Recognition.SpeechRecognitionEngine
$rec.LoadGrammar((New-Object System.Speech.Recognition.DictationGrammar))
$rec.SetInputToDefaultAudioDevice()
$res = $rec.Recognize((New-TimeSpan -Seconds 8))
if ($res) { Write-Output $res.Text }
"#;
            let mut cmd = std::process::Command::new("powershell");
            cmd.args(["-NoProfile", "-Command", ps])
                .creation_flags(CREATE_NO_WINDOW);
            let out = cmd.output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err("VOICE_FAILED".to_string());
            }
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Err("VOICE_UNSUPPORTED".to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn resize_pet_window(window: tauri::WebviewWindow, width: f64, height: f64) {
    let sf = window.scale_factor().unwrap_or(1.0);
    let old_pos = window.outer_position().ok();
    let old_size = window.outer_size().ok();

    let _ = window.set_size(LogicalSize::new(width, height));

    if let (Some(pos), Some(size)) = (old_pos, old_size) {
        let new_w_phys = (width * sf).round();
        let dx = ((size.width as f64 - new_w_phys) / 2.0).round() as i32;
        if dx != 0 {
            let _ = window.set_position(PhysicalPosition::new(pos.x + dx, pos.y));
        }
    }
}

#[tauri::command]
fn save_window_pos(x: f64, y: f64, tracker: State<IpcTracker>) {
    let mut cfg = load_config();
    cfg.pos_x = Some(x);
    cfg.pos_y = Some(y);
    save_config(&cfg);
    let cm = file_mtime_nanos(&config_file());
    *tracker.last_config_mtime.lock().unwrap() = cm;
}

fn validate_loopback_addr(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.to_lowercase().starts_with("https://") {
        return Err("仅支持本机 HTTP 连接".to_string());
    }
    let cleaned = trimmed
        .strip_prefix("http://")
        .unwrap_or(trimmed)
        .trim_end_matches('/');
    if cleaned.contains('\r') || cleaned.contains('\n') || cleaned.contains(' ') {
        return Err("非法地址格式".to_string());
    }
    let (host, port_str) = if let Some(rest) = cleaned.strip_prefix('[') {
        let mut parts = rest.split("]:");
        let h = parts.next().unwrap_or("");
        let p = parts.next().unwrap_or("");
        (h, p)
    } else {
        let mut parts = cleaned.rsplitn(2, ':');
        let p = parts.next().unwrap_or("");
        let h = parts.next().unwrap_or("");
        (h, p)
    };
    let is_loopback = host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "::1";
    let port_ok = port_str.parse::<u16>().map(|p| p > 0).unwrap_or(false);
    if !is_loopback || !port_ok {
        return Err("仅允许连接合法的本机回环地址与端口".to_string());
    }
    Ok(cleaned.to_string())
}

#[tauri::command]
async fn create_conversation(prompt: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return Err("内容不能为空".to_string());
        }

        let raw = fs::read_to_string(ls_bridge_file())
            .map_err(|_| "尚未连接到 Antigravity，请先在 Antigravity 中发一条消息以建立连接".to_string())?;
        let info: LsBridgeInfo = serde_json::from_str(&raw)
            .map_err(|_| "连接信息格式无效".to_string())?;

        let addr = validate_loopback_addr(&info.ls_address)?;
        let token = info.csrf_token.trim();
        if token.is_empty() || token.contains('\r') || token.contains('\n') {
            return Err("无效的 CSRF 令牌".to_string());
        }

        let mut body_obj = serde_json::json!({
            "prompt": [{ "text": trimmed }]
        });
        if !info.project_id.is_empty() {
            body_obj["projectId"] = serde_json::json!(info.project_id);
        }
        let body = serde_json::to_string(&body_obj).map_err(|e| e.to_string())?;

        let mut stream = TcpStream::connect(&addr)
            .map_err(|e| format!("无法连接 Antigravity ({}): {}", addr, e))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(8)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

        let req = format!(
            "POST /product.v1.ConversationService/CreateConversation HTTP/1.1\r\n\
             Host: {}\r\n\
             Content-Type: application/json\r\n\
             Connect-Protocol-Version: 1\r\n\
             x-antigravity-csrf-token: {}\r\n\
             Content-Length: {}\r\n\
             Connection: close\r\n\r\n{}",
            addr,
            token,
            body.as_bytes().len(),
            body
        );

        stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("发送请求失败: {}", e))?;

        let mut resp = String::new();
        let _ = stream.read_to_string(&mut resp);

        let status_line = resp.lines().next().unwrap_or("");
        let status_code = status_line.split_whitespace().nth(1).unwrap_or("");
        if status_code != "200" {
            return Err(format!("创建会话失败 ({})", status_line));
        }

        focus_antigravity();
        Ok("ok".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn focus_antigravity() {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .args(["-a", "Antigravity"])
            .spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let ps = r#"
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class WinFocus { [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd); [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow); }'
$p = Get-Process -Name 'Antigravity*' -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if ($p) { [WinFocus]::ShowWindow($p.MainWindowHandle, 9); [WinFocus]::SetForegroundWindow($p.MainWindowHandle) }
"#;
        let mut cmd = std::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.spawn();
    }
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    let _ = fs::remove_file(pid_file());
    app.exit(0);
}

fn is_pos_on_any_monitor(app: &tauri::App, x: i32, y: i32) -> bool {
    let Ok(monitors) = app.available_monitors() else {
        return false;
    };
    for m in monitors {
        let mp = m.position();
        let ms = m.size();
        if x >= mp.x - 40
            && x <= mp.x + ms.width as i32 - 40
            && y >= mp.y - 40
            && y <= mp.y + ms.height as i32 - 40
        {
            return true;
        }
    }
    false
}

fn main() {
    ensure_private_run_dirs();

    // OS-level cross-platform single-instance lock (auto-released by kernel even on SIGKILL)
    let _instance_lock = match fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(instance_lock_file())
    {
        Ok(file) => {
            if file.try_lock().is_err() {
                return;
            }
            Some(file)
        }
        Err(_) => None,
    };

    let _ = fs::write(pid_file(), format!("{}\n", std::process::id()));
    let init_config_mtime = file_mtime_nanos(&config_file());
    let init_state_mtime = file_mtime_nanos(&state_file());

    tauri::Builder::default()
        .manage(IpcTracker {
            last_state_mtime: Mutex::new(init_state_mtime),
            last_config_mtime: Mutex::new(init_config_mtime),
            last_tasks_digest: Mutex::new(String::new()),
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            if std::env::var("AGY_PET_FOLLOW_SIDECAR").ok().as_deref() == Some("1") {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    let hb = sidecar_heartbeat_file();
                    let mut misses: u32 = 0;
                    loop {
                        std::thread::sleep(Duration::from_secs(2));
                        let alive = fs::metadata(&hb)
                            .and_then(|m| m.modified())
                            .ok()
                            .and_then(|t| t.elapsed().ok())
                            .map(|elapsed| elapsed < Duration::from_secs(8))
                            .unwrap_or(false);
                        if alive {
                            misses = 0;
                        } else {
                            misses += 1;
                            if misses >= 3 {
                                let _ = fs::remove_file(pid_file());
                                handle.exit(0);
                                break;
                            }
                        }
                    }
                });
            }

            if let Some(win) = app.get_webview_window("main") {
                let cfg = load_config();
                let pet_w = (192.0 * cfg.scale).round().max(80.0);
                let pet_h = (208.0 * cfg.scale).round().max(80.0);
                let w = (pet_w + 24.0).max(150.0);
                let h = pet_h + 56.0;
                let _ = win.set_size(LogicalSize::new(w, h));
                if let (Some(x), Some(y)) = (cfg.pos_x, cfg.pos_y) {
                    let ix = x as i32;
                    let iy = y as i32;
                    if is_pos_on_any_monitor(app, ix, iy) {
                        let _ = win.set_position(PhysicalPosition::new(ix, iy));
                    }
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            read_pet_sheet,
            poll_ipc,
            get_pointer_and_bounds,
            set_window_pos_fast,
            record_native_voice,
            resize_pet_window,
            save_window_pos,
            create_conversation,
            focus_antigravity,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running Agy Pet");

    let _ = fs::remove_file(pid_file());
}

pub mod bridge;
pub mod config;
pub mod ipc;
pub mod paths;
pub mod pets;
pub mod voice;
pub mod window;

use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{LogicalSize, Manager, PhysicalPosition};

fn spawn_ls_task_poller(ls_snapshot: Arc<Mutex<Option<ipc::LsSnapshot>>>) {
    std::thread::spawn(move || loop {
        if let Some(running) = bridge::fetch_ls_running_conversations() {
            if let Ok(mut guard) = ls_snapshot.lock() {
                *guard = Some(ipc::LsSnapshot {
                    fetched_at: paths::now_secs(),
                    running,
                });
            }
        }
        std::thread::sleep(Duration::from_millis(1500));
    });
}

fn spawn_sidecar_watchdog(handle: tauri::AppHandle) {
    std::thread::spawn(move || {
        let hb = paths::sidecar_heartbeat_file();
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
                    let _ = fs::remove_file(paths::pid_file());
                    handle.exit(0);
                    break;
                }
            }
        }
    });
}

pub fn run() {
    paths::ensure_private_run_dirs();

    // OS-level cross-platform single-instance lock (auto-released by kernel even on SIGKILL)
    let _instance_lock = match fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(paths::instance_lock_file())
    {
        Ok(file) => {
            if file.try_lock().is_err() {
                return;
            }
            Some(file)
        }
        Err(_) => None,
    };

    let _ = fs::write(paths::pid_file(), format!("{}\n", std::process::id()));
    let _ = ipc::drain_commands(&paths::cmds_dir());
    let init_config_mtime = paths::file_mtime_nanos(&paths::config_file());
    let init_state_mtime = paths::file_mtime_nanos(&paths::state_file());

    let ls_snapshot: Arc<Mutex<Option<ipc::LsSnapshot>>> = Arc::new(Mutex::new(None));
    let ls_snapshot_bg = Arc::clone(&ls_snapshot);

    tauri::Builder::default()
        .manage(ipc::IpcTracker::new(
            init_state_mtime,
            init_config_mtime,
            ls_snapshot,
        ))
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            spawn_ls_task_poller(ls_snapshot_bg);

            if std::env::var("AGY_PET_FOLLOW_SIDECAR").ok().as_deref() == Some("1") {
                spawn_sidecar_watchdog(app.handle().clone());
            }

            if let Some(win) = app.get_webview_window("main") {
                let cfg = config::load_config();
                let pet_w = (192.0 * cfg.scale).round().max(80.0);
                let pet_h = (208.0 * cfg.scale).round().max(80.0);
                let w = (pet_w + 24.0).max(150.0);
                let h = pet_h + 56.0;
                let _ = win.set_size(LogicalSize::new(w, h));
                if let (Some(x), Some(y)) = (cfg.pos_x, cfg.pos_y) {
                    let ix = x as i32;
                    let iy = y as i32;
                    if window::is_pos_on_any_monitor(app, ix, iy) {
                        let _ = win.set_position(PhysicalPosition::new(ix, iy));
                    }
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            pets::get_snapshot,
            pets::read_pet_sheet,
            ipc::poll_ipc,
            window::get_pointer_and_bounds,
            window::set_window_pos_fast,
            voice::record_native_voice,
            window::resize_pet_window,
            window::save_window_pos,
            bridge::create_conversation,
            bridge::focus_antigravity,
            window::quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running Agy Pet");

    let _ = fs::remove_file(paths::pid_file());
}

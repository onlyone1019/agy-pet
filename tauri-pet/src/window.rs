use serde::Serialize;
use std::fs;
use tauri::{LogicalSize, PhysicalPosition, State};

use crate::config::{load_config, save_config};
use crate::ipc::IpcTracker;
use crate::paths;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PointerAndBounds {
    pub cursor_x: f64,
    pub cursor_y: f64,
    pub win_x: f64,
    pub win_y: f64,
    pub win_w: f64,
    pub win_h: f64,
    pub scale_factor: f64,
    pub mon_min_x: f64,
    pub mon_max_x: f64,
}

pub fn compute_centered_dx(old_width_phys: u32, new_width_logical: f64, scale_factor: f64) -> i32 {
    let new_w_phys = (new_width_logical * scale_factor).round();
    ((old_width_phys as f64 - new_w_phys) / 2.0).round() as i32
}

pub fn is_point_in_monitor_rect(x: i32, y: i32, mx: i32, my: i32, mw: u32, mh: u32) -> bool {
    x >= mx - 40 && x <= mx + mw as i32 - 40 && y >= my - 40 && y <= my + mh as i32 - 40
}

pub fn is_pos_on_any_monitor(app: &tauri::App, x: i32, y: i32) -> bool {
    let Ok(monitors) = app.available_monitors() else {
        return false;
    };
    for m in monitors {
        let mp = m.position();
        let ms = m.size();
        if is_point_in_monitor_rect(x, y, mp.x, mp.y, ms.width, ms.height) {
            return true;
        }
    }
    false
}

#[tauri::command]
pub fn get_pointer_and_bounds(window: tauri::WebviewWindow) -> Option<PointerAndBounds> {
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
pub fn set_window_pos_fast(window: tauri::WebviewWindow, x: i32, y: i32) {
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

#[tauri::command]
pub fn resize_pet_window(window: tauri::WebviewWindow, width: f64, height: f64) {
    let sf = window.scale_factor().unwrap_or(1.0);
    let old_pos = window.outer_position().ok();
    let old_size = window.outer_size().ok();

    let _ = window.set_size(LogicalSize::new(width, height));

    if let (Some(pos), Some(size)) = (old_pos, old_size) {
        let dx = compute_centered_dx(size.width, width, sf);
        if dx != 0 {
            let _ = window.set_position(PhysicalPosition::new(pos.x + dx, pos.y));
        }
    }
}

#[tauri::command]
pub fn save_window_pos(x: f64, y: f64, tracker: State<IpcTracker>) {
    let mut cfg = load_config();
    cfg.pos_x = Some(x);
    cfg.pos_y = Some(y);
    save_config(&cfg);
    let cm = paths::file_mtime_nanos(&paths::config_file());
    *tracker.last_config_mtime.lock().unwrap() = cm;
}

#[tauri::command]
pub fn quit_app(app: tauri::AppHandle) {
    let _ = fs::remove_file(paths::pid_file());
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centered_dx_shifts_window_symmetrically() {
        // Expanding from 160 -> 316 logical at 2x scale: (320 - 632) / 2 = -156
        assert_eq!(compute_centered_dx(320, 316.0, 2.0), -156);
        // Collapsing back 316 -> 160 logical at 2x scale: (632 - 320) / 2 = +156
        assert_eq!(compute_centered_dx(632, 160.0, 2.0), 156);
        assert_eq!(compute_centered_dx(320, 160.0, 2.0), 0);
    }

    #[test]
    fn monitor_rect_bounds_check() {
        assert!(is_point_in_monitor_rect(100, 100, 0, 0, 1920, 1080));
        assert!(is_point_in_monitor_rect(-40, -40, 0, 0, 1920, 1080));
        assert!(!is_point_in_monitor_rect(-41, 100, 0, 0, 1920, 1080));
        assert!(!is_point_in_monitor_rect(1900, 100, 0, 0, 1920, 1080));
    }
}

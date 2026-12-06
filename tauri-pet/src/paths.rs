use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn home_dir() -> PathBuf {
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

pub fn data_root() -> PathBuf {
    home_dir().join(".antigravity")
}

pub fn pets_dir() -> PathBuf {
    data_root().join("pets")
}

pub fn run_dir() -> PathBuf {
    data_root().join("run")
}

pub fn cmds_dir() -> PathBuf {
    run_dir().join("cmds")
}

pub fn tasks_dir() -> PathBuf {
    run_dir().join("tasks")
}

pub fn ensure_private_run_dirs() {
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

pub fn config_file() -> PathBuf {
    data_root().join("pet-config.json")
}

pub fn pid_file() -> PathBuf {
    run_dir().join("pet.pid")
}

pub fn state_file() -> PathBuf {
    run_dir().join("state.json")
}

pub fn ls_bridge_file() -> PathBuf {
    run_dir().join("ls.json")
}

pub fn sidecar_heartbeat_file() -> PathBuf {
    run_dir().join("sidecar.hb")
}

pub fn instance_lock_file() -> PathBuf {
    run_dir().join("pet.lock")
}

pub fn file_mtime_nanos(path: &Path) -> u128 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

pub fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

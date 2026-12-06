use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::paths;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub selected_pet_id: Option<String>,
    #[serde(default = "default_scale")]
    pub scale: f64,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default)]
    pub auto_patrol: bool,
    #[serde(default = "default_true")]
    pub mouse_look: bool,
    #[serde(default = "default_true")]
    pub show_bubble: bool,
    #[serde(default)]
    pub pos_x: Option<f64>,
    #[serde(default)]
    pub pos_y: Option<f64>,
}

fn default_true() -> bool {
    true
}

fn default_scale() -> f64 {
    0.75
}

fn default_opacity() -> f64 {
    1.0
}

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

pub fn load_config_from(path: &Path) -> AppConfig {
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config_to(path: &Path, cfg: &AppConfig) {
    let Some(parent) = path.parent() else {
        return;
    };
    let _ = fs::create_dir_all(parent);
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let tmp = parent.join(format!(".pet-config.{}.tmp", std::process::id()));
        if fs::write(&tmp, format!("{}\n", json)).is_ok() {
            for attempt in 0..3 {
                if fs::rename(&tmp, path).is_ok() {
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

pub fn load_config() -> AppConfig {
    load_config_from(&paths::config_file())
}

pub fn save_config(cfg: &AppConfig) {
    save_config_to(&paths::config_file(), cfg);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "agy-pet-test-{}-{}-{}",
            label,
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn partial_json_uses_defaults() {
        let cfg: AppConfig = serde_json::from_str(r#"{"scale": 1.25}"#).unwrap();
        assert!(cfg.enabled);
        assert_eq!(cfg.scale, 1.25);
        assert_eq!(cfg.opacity, 1.0);
        assert!(!cfg.auto_patrol);
        assert!(cfg.mouse_look);
        assert!(cfg.show_bubble);
        assert_eq!(cfg.selected_pet_id, None);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = unique_temp_dir("cfg-rt");
        let file = dir.join("pet-config.json");
        let original = AppConfig {
            selected_pet_id: Some("lumina".to_string()),
            scale: 0.9,
            opacity: 0.85,
            auto_patrol: true,
            pos_x: Some(120.0),
            pos_y: Some(240.0),
            ..AppConfig::default()
        };

        save_config_to(&file, &original);
        let loaded = load_config_from(&file);
        assert_eq!(loaded, original);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_or_missing_file_falls_back_to_default() {
        let dir = unique_temp_dir("cfg-bad");
        let missing = dir.join("missing.json");
        assert_eq!(load_config_from(&missing), AppConfig::default());

        let corrupt = dir.join("corrupt.json");
        fs::write(&corrupt, "{not valid json").unwrap();
        assert_eq!(load_config_from(&corrupt), AppConfig::default());

        let _ = fs::remove_dir_all(&dir);
    }
}

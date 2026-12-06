use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{load_config, AppConfig};
use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetManifest {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub spritesheet_path: Option<String>,
    #[serde(default)]
    pub sprite_version_number: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PetEntry {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub version: u32,
    pub sheet_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub config: AppConfig,
    pub pets: Vec<PetEntry>,
    pub pets_dir: String,
}

pub fn resolve_safe_sheet(pet_dir: &Path, rel: &str) -> Option<PathBuf> {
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

pub fn scan_pets_in(dir: &Path) -> Vec<PetEntry> {
    let _ = fs::create_dir_all(dir);
    let mut list = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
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

    list.sort_by_key(|a| a.display_name.to_lowercase());
    list
}

pub fn scan_pets() -> Vec<PetEntry> {
    scan_pets_in(&paths::pets_dir())
}

#[tauri::command]
pub fn get_snapshot() -> Snapshot {
    Snapshot {
        config: load_config(),
        pets: scan_pets(),
        pets_dir: paths::pets_dir().to_string_lossy().to_string(),
    }
}

#[tauri::command]
pub fn read_pet_sheet(pet_id: String) -> Result<String, String> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(label: &str) -> PathBuf {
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
    fn resolve_safe_sheet_blocks_traversal_and_bad_extensions() {
        let root = unique_temp_dir("sheet-sec");
        let pet_dir = root.join("cat");
        fs::create_dir_all(&pet_dir).unwrap();
        fs::write(root.join("outside.png"), b"png").unwrap();
        fs::write(pet_dir.join("spritesheet.webp"), b"webp").unwrap();
        fs::write(pet_dir.join("evil.svg"), b"<svg/>").unwrap();

        assert!(resolve_safe_sheet(&pet_dir, "spritesheet.webp").is_some());
        assert!(resolve_safe_sheet(&pet_dir, "../outside.png").is_none());
        assert!(resolve_safe_sheet(&pet_dir, "/etc/passwd").is_none());
        assert!(resolve_safe_sheet(&pet_dir, "evil.svg").is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_pets_filters_hidden_falls_back_and_sorts_case_insensitively() {
        let root = unique_temp_dir("scan-pets");

        // Hidden dir should be skipped
        let hidden = root.join(".hidden");
        fs::create_dir_all(&hidden).unwrap();
        fs::write(hidden.join("pet.json"), r#"{"id":"h","displayName":"Aaa"}"#).unwrap();
        fs::write(hidden.join("spritesheet.png"), b"png").unwrap();

        // Pet with explicit id & displayName
        let p1 = root.join("zeta");
        fs::create_dir_all(&p1).unwrap();
        fs::write(
            p1.join("pet.json"),
            r#"{"id":"zeta","displayName":"Zeta","spriteVersionNumber":2}"#,
        )
        .unwrap();
        fs::write(p1.join("spritesheet.webp"), b"webp").unwrap();

        // Pet with empty id -> falls back to folder name, png fallback
        let p2 = root.join("alpha");
        fs::create_dir_all(&p2).unwrap();
        fs::write(p2.join("pet.json"), r#"{"displayName":"beta"}"#).unwrap();
        fs::write(p2.join("spritesheet.png"), b"png").unwrap();

        let pets = scan_pets_in(&root);
        assert_eq!(pets.len(), 2);
        assert_eq!(pets[0].id, "alpha");
        assert_eq!(pets[0].display_name, "beta");
        assert_eq!(pets[1].id, "zeta");
        assert_eq!(pets[1].display_name, "Zeta");

        let _ = fs::remove_dir_all(&root);
    }
}

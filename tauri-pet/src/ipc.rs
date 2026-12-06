use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::State;

use crate::bridge::LsRunningConv;
use crate::config::{load_config, AppConfig};
use crate::paths;

const OFFLINE_TASK_TTL_SECS: f64 = 900.0;
const LS_SNAPSHOT_MAX_AGE_SECS: f64 = 10.0;
const HOOK_DETAIL_MAX_AGE_SECS: f64 = 300.0;
const NEW_HOOK_GRACE_SECS: f64 = 5.0;
const MAX_ACTIVE_TASKS: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookStatePayload {
    pub state: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub ts: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlCommandPayload {
    pub action: String,
    #[serde(default)]
    pub pet_id: Option<String>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub scale: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveTask {
    pub id: String,
    pub state: String,
    pub title: String,
    pub detail: String,
    #[serde(default)]
    pub ts: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PollResult {
    pub hook_state: Option<HookStatePayload>,
    pub commands: Vec<ControlCommandPayload>,
    pub config_updated: Option<AppConfig>,
    pub active_tasks: Option<Vec<ActiveTask>>,
}

#[derive(Debug, Clone)]
pub struct LsSnapshot {
    pub fetched_at: f64,
    pub running: Vec<LsRunningConv>,
}

pub struct IpcTracker {
    pub last_state_mtime: Mutex<u128>,
    pub last_config_mtime: Mutex<u128>,
    pub last_tasks_digest: Mutex<String>,
    pub ls_snapshot: Arc<Mutex<Option<LsSnapshot>>>,
}

impl IpcTracker {
    pub fn new(
        init_state_mtime: u128,
        init_config_mtime: u128,
        ls_snapshot: Arc<Mutex<Option<LsSnapshot>>>,
    ) -> Self {
        Self {
            last_state_mtime: Mutex::new(init_state_mtime),
            last_config_mtime: Mutex::new(init_config_mtime),
            last_tasks_digest: Mutex::new(String::new()),
            ls_snapshot,
        }
    }
}

pub fn collect_active_tasks(
    dir: &Path,
    now: f64,
    ls_snapshot: Option<&LsSnapshot>,
) -> Vec<ActiveTask> {
    let mut hook_map: HashMap<String, (PathBuf, ActiveTask)> = HashMap::new();
    if let Ok(entries) = fs::read_dir(dir) {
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
                    hook_map.insert(task.id.clone(), (path, task));
                }
            }
        }
    }

    let fresh_ls = ls_snapshot.filter(|s| (now - s.fetched_at) <= LS_SNAPSHOT_MAX_AGE_SECS);
    let mut current_tasks: Vec<ActiveTask> = Vec::new();

    if let Some(snap) = fresh_ls {
        let mut ls_ids: HashSet<&str> = HashSet::new();
        for conv in &snap.running {
            ls_ids.insert(conv.id.as_str());
            let hook = hook_map.get(&conv.id).map(|(_, t)| t);
            let title = if !conv.title.is_empty() {
                conv.title.clone()
            } else if let Some(h) = hook {
                if !h.title.is_empty() && h.title != "Antigravity 对话" {
                    h.title.clone()
                } else if !conv.summary.is_empty() {
                    conv.summary.clone()
                } else {
                    "Antigravity 对话".to_string()
                }
            } else if !conv.summary.is_empty() {
                conv.summary.clone()
            } else {
                "Antigravity 对话".to_string()
            };

            let (state, detail, ts) = if let Some(h) = hook {
                if (now - h.ts) <= HOOK_DETAIL_MAX_AGE_SECS {
                    let st = match h.state.as_str() {
                        "waiting" | "running" | "review" => h.state.clone(),
                        _ => "running".to_string(),
                    };
                    let dt = if h.detail.is_empty() {
                        "正在执行任务…".to_string()
                    } else {
                        h.detail.clone()
                    };
                    (st, dt, h.ts)
                } else {
                    (
                        "running".to_string(),
                        "正在执行任务…".to_string(),
                        now - (conv.order as f64) * 0.01,
                    )
                }
            } else {
                (
                    "running".to_string(),
                    "正在执行任务…".to_string(),
                    now - (conv.order as f64) * 0.01,
                )
            };

            current_tasks.push(ActiveTask {
                id: conv.id.clone(),
                state,
                title,
                detail,
                ts,
            });
        }

        for (id, (path, task)) in &hook_map {
            if !ls_ids.contains(id.as_str()) {
                if (now - task.ts) <= NEW_HOOK_GRACE_SECS {
                    current_tasks.push(task.clone());
                } else {
                    let _ = fs::remove_file(path);
                }
            }
        }
    } else {
        for (_, (path, task)) in hook_map {
            if (now - task.ts) <= OFFLINE_TASK_TTL_SECS {
                current_tasks.push(task);
            } else {
                let _ = fs::remove_file(&path);
            }
        }
    }

    current_tasks.sort_by(|a, b| b.ts.partial_cmp(&a.ts).unwrap_or(std::cmp::Ordering::Equal));
    current_tasks.truncate(MAX_ACTIVE_TASKS);
    current_tasks
}

pub fn drain_commands(dir: &Path) -> Vec<ControlCommandPayload> {
    let mut commands = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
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
    commands
}

#[tauri::command]
pub fn poll_ipc(tracker: State<IpcTracker>) -> PollResult {
    let mut hook_state = None;
    let mut config_updated = None;
    let mut active_tasks = None;

    let sf = paths::state_file();
    let sm = paths::file_mtime_nanos(&sf);
    if sm > 0 {
        let mut last = tracker.last_state_mtime.lock().unwrap();
        if sm > *last {
            *last = sm;
            if let Ok(raw) = fs::read_to_string(&sf) {
                hook_state = serde_json::from_str::<HookStatePayload>(&raw).ok();
            }
        }
    }

    let ls_snap = tracker.ls_snapshot.lock().ok().and_then(|g| g.clone());
    let current_tasks =
        collect_active_tasks(&paths::tasks_dir(), paths::now_secs(), ls_snap.as_ref());
    let digest = serde_json::to_string(&current_tasks).unwrap_or_default();
    {
        let mut last = tracker.last_tasks_digest.lock().unwrap();
        if *last != digest {
            *last = digest;
            active_tasks = Some(current_tasks);
        }
    }

    let cf = paths::config_file();
    let cm = paths::file_mtime_nanos(&cf);
    if cm > 0 {
        let mut last = tracker.last_config_mtime.lock().unwrap();
        if cm > *last {
            *last = cm;
            config_updated = Some(load_config());
        }
    }

    let commands = drain_commands(&paths::cmds_dir());

    PollResult {
        hook_state,
        commands,
        config_updated,
        active_tasks,
    }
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
    fn collect_active_tasks_offline_prunes_stale_sorts_desc_and_truncates() {
        let dir = unique_temp_dir("tasks-offline");
        let now = 2_000.0;

        let write_task = |name: &str, id: &str, ts: f64| {
            let t = ActiveTask {
                id: id.to_string(),
                state: "running".to_string(),
                title: id.to_string(),
                detail: "work".to_string(),
                ts,
            };
            fs::write(dir.join(name), serde_json::to_string(&t).unwrap()).unwrap();
        };

        write_task("stale.json", "stale", now - 950.0);
        write_task("t1.json", "t1", now - 120.0);
        write_task("t2.json", "t2", now - 10.0);
        write_task("t3.json", "t3", now - 5.0);
        write_task("t4.json", "t4", now - 20.0);
        write_task("t5.json", "t5", now - 60.0);
        write_task(".hidden.json", "hidden", now - 1.0);

        let tasks = collect_active_tasks(&dir, now, None);
        assert_eq!(tasks.len(), 4);
        assert_eq!(tasks[0].id, "t3");
        assert_eq!(tasks[1].id, "t2");
        assert_eq!(tasks[2].id, "t4");
        assert_eq!(tasks[3].id, "t5");
        assert!(!dir.join("stale.json").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn collect_active_tasks_merges_ls_running_with_hooks_and_prunes_idle() {
        let dir = unique_temp_dir("tasks-ls");
        let now = 2_000.0;

        let write_task = |name: &str, id: &str, detail: &str, ts: f64| {
            let t = ActiveTask {
                id: id.to_string(),
                state: "review".to_string(),
                title: "hook title".to_string(),
                detail: detail.to_string(),
                ts,
            };
            fs::write(dir.join(name), serde_json::to_string(&t).unwrap()).unwrap();
        };

        write_task("c1.json", "c1", "正在阅读 main.rs", now - 60.0);
        write_task("idle.json", "idle", "old work", now - 20.0);
        write_task("fresh.json", "fresh", "刚启动", now - 2.0);

        let snap = LsSnapshot {
            fetched_at: now - 1.0,
            running: vec![
                LsRunningConv {
                    id: "c1".to_string(),
                    title: "主任务 1".to_string(),
                    summary: String::new(),
                    order: 0,
                },
                LsRunningConv {
                    id: "c2".to_string(),
                    title: "主任务 2".to_string(),
                    summary: String::new(),
                    order: 1,
                },
            ],
        };

        let tasks = collect_active_tasks(&dir, now, Some(&snap));
        assert_eq!(tasks.len(), 3);
        let c1 = tasks.iter().find(|t| t.id == "c1").unwrap();
        assert_eq!(c1.title, "主任务 1");
        assert_eq!(c1.detail, "正在阅读 main.rs");
        assert_eq!(c1.state, "review");

        let c2 = tasks.iter().find(|t| t.id == "c2").unwrap();
        assert_eq!(c2.title, "主任务 2");
        assert_eq!(c2.detail, "正在执行任务…");

        assert!(tasks.iter().any(|t| t.id == "fresh"));
        assert!(!dir.join("idle.json").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn drain_commands_reads_in_order_and_removes_files() {
        let dir = unique_temp_dir("cmds");
        fs::write(dir.join("cmd-002.json"), r#"{"action":"show"}"#).unwrap();
        fs::write(dir.join("cmd-001.json"), r#"{"action":"hide"}"#).unwrap();
        fs::write(dir.join("other.json"), r#"{"action":"quit"}"#).unwrap();

        let cmds = drain_commands(&dir);
        assert_eq!(cmds.len(), 2);
        assert_eq!(cmds[0].action, "hide");
        assert_eq!(cmds[1].action, "show");
        assert!(!dir.join("cmd-001.json").exists());
        assert!(!dir.join("cmd-002.json").exists());
        assert!(dir.join("other.json").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}

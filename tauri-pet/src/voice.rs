#[cfg(target_os = "macos")]
use serde::Deserialize;
#[cfg(target_os = "macos")]
use std::fs;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "macos")]
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(target_os = "macos")]
use crate::paths;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[tauri::command]
pub async fn record_native_voice() -> Result<String, String> {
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
            let result_file = paths::run_dir().join(unique_name);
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

            let raw =
                fs::read_to_string(&result_file).map_err(|_| "VOICE_NO_RESULT".to_string())?;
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

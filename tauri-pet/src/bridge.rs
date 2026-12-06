use serde::Deserialize;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::time::Duration;

use crate::paths;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LsBridgeInfo {
    pub ls_address: String,
    pub csrf_token: String,
    #[serde(default)]
    pub project_id: String,
}

pub fn validate_loopback_addr(raw: &str) -> Result<String, String> {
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
    let is_loopback =
        host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "::1";
    let port_ok = port_str.parse::<u16>().map(|p| p > 0).unwrap_or(false);
    if !is_loopback || !port_ok {
        return Err("仅允许连接合法的本机回环地址与端口".to_string());
    }
    Ok(cleaned.to_string())
}

pub fn parse_http_status_code(resp: &str) -> (&str, &str) {
    let status_line = resp.lines().next().unwrap_or("");
    let status_code = status_line.split_whitespace().nth(1).unwrap_or("");
    (status_line, status_code)
}

#[derive(Debug, Clone, PartialEq)]
pub struct LsRunningConv {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub order: usize,
}

pub fn clip_chars(raw: &str, max_chars: usize) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return String::new();
    }
    let mut chars = collapsed.chars();
    let clipped: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{clipped}…")
    } else {
        clipped
    }
}

pub fn decode_chunked_body(raw: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < raw.len() {
        let rel_end = raw[pos..].windows(2).position(|w| w == b"\r\n")?;
        let line = std::str::from_utf8(&raw[pos..pos + rel_end]).ok()?;
        let hex_part = line.split(';').next().unwrap_or("").trim();
        let chunk_len = usize::from_str_radix(hex_part, 16).ok()?;
        pos += rel_end + 2;
        if chunk_len == 0 {
            return Some(out);
        }
        if pos.checked_add(chunk_len)? > raw.len() {
            return None;
        }
        out.extend_from_slice(&raw[pos..pos + chunk_len]);
        pos += chunk_len;
        if pos + 2 <= raw.len() && &raw[pos..pos + 2] == b"\r\n" {
            pos += 2;
        }
    }
    Some(out)
}

pub fn fetch_ls_running_conversations() -> Option<Vec<LsRunningConv>> {
    let raw = fs::read_to_string(paths::ls_bridge_file()).ok()?;
    let info: LsBridgeInfo = serde_json::from_str(&raw).ok()?;
    let addr = validate_loopback_addr(&info.ls_address).ok()?;
    let token = info.csrf_token.trim();
    if token.is_empty() || token.contains('\r') || token.contains('\n') {
        return None;
    }

    let body = r#"{"pageSize":25}"#;
    let mut stream = TcpStream::connect(&addr).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(900)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    let req = format!(
        "POST /product.v1.ConversationService/ListConversations HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Content-Type: application/json\r\n\
         Connect-Protocol-Version: 1\r\n\
         x-antigravity-csrf-token: {token}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes()).ok()?;

    let mut buf = Vec::new();
    let _ = stream.take(512 * 1024).read_to_end(&mut buf);
    let header_end = buf.windows(4).position(|w| w == b"\r\n\r\n")?;
    let headers_str = std::str::from_utf8(&buf[..header_end]).ok()?;
    let (_, status_code) = parse_http_status_code(headers_str);
    if status_code != "200" {
        return None;
    }

    let is_chunked = headers_str.lines().any(|l| {
        let lower = l.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let raw_body = &buf[header_end + 4..];
    let decoded;
    let json_bytes = if is_chunked {
        decoded = decode_chunked_body(raw_body)?;
        decoded.as_slice()
    } else {
        raw_body
    };

    let val: serde_json::Value = serde_json::from_slice(json_bytes).ok()?;
    let convs = val.get("conversations")?.as_array()?;
    let mut running = Vec::new();
    for (idx, c) in convs.iter().enumerate() {
        let run_state = c
            .get("state")
            .and_then(|s| s.get("runState"))
            .and_then(|r| r.as_str())
            .unwrap_or("");
        if run_state != "RUN_STATE_RUNNING" {
            continue;
        }
        let parent = c
            .get("metadata")
            .and_then(|m| m.get("parentConversationId"))
            .and_then(|p| p.as_str())
            .unwrap_or("");
        if !parent.is_empty() {
            continue;
        }
        let id = c.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
        if id.is_empty() {
            continue;
        }
        let title = c
            .get("annotations")
            .and_then(|a| a.get("title"))
            .and_then(|v| v.as_str())
            .map(|s| clip_chars(s, 24))
            .unwrap_or_default();
        let summary = c
            .get("state")
            .and_then(|s| s.get("summary"))
            .and_then(|v| v.as_str())
            .map(|s| clip_chars(s, 24))
            .unwrap_or_default();
        running.push(LsRunningConv {
            id: id.to_string(),
            title,
            summary,
            order: idx,
        });
    }
    Some(running)
}

#[tauri::command]
pub async fn create_conversation(prompt: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let trimmed = prompt.trim();
        if trimmed.is_empty() {
            return Err("内容不能为空".to_string());
        }

        let raw = fs::read_to_string(paths::ls_bridge_file()).map_err(|_| {
            "尚未连接到 Antigravity，请先在 Antigravity 中发一条消息以建立连接".to_string()
        })?;
        let info: LsBridgeInfo =
            serde_json::from_str(&raw).map_err(|_| "连接信息格式无效".to_string())?;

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
            body.len(),
            body
        );

        stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("发送请求失败: {}", e))?;

        let mut resp = String::new();
        let _ = stream.read_to_string(&mut resp);

        let (status_line, status_code) = parse_http_status_code(&resp);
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
pub fn focus_antigravity() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_loopback_addresses() {
        assert_eq!(
            validate_loopback_addr("127.0.0.1:4242").unwrap(),
            "127.0.0.1:4242"
        );
        assert_eq!(
            validate_loopback_addr("http://localhost:8080/").unwrap(),
            "localhost:8080"
        );
        assert_eq!(
            validate_loopback_addr("  http://[::1]:9000/  ").unwrap(),
            "[::1]:9000"
        );
        assert_eq!(
            validate_loopback_addr("LOCALHOST:1234").unwrap(),
            "LOCALHOST:1234"
        );
    }

    #[test]
    fn rejects_non_loopback_https_bad_port_and_injection() {
        assert!(validate_loopback_addr("https://127.0.0.1:8080").is_err());
        assert!(validate_loopback_addr("192.168.1.10:8080").is_err());
        assert!(validate_loopback_addr("example.com:80").is_err());
        assert!(validate_loopback_addr("127.0.0.1:0").is_err());
        assert!(validate_loopback_addr("127.0.0.1").is_err());
        assert!(validate_loopback_addr("127.0.0.1:8080\r\nX-Evil: 1").is_err());
        assert!(validate_loopback_addr("127.0.0.1:8080 /evil").is_err());
    }

    #[test]
    fn parses_http_status_line() {
        assert_eq!(
            parse_http_status_code("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}"),
            ("HTTP/1.1 200 OK", "200")
        );
        assert_eq!(
            parse_http_status_code("HTTP/1.1 403 Forbidden\r\n"),
            ("HTTP/1.1 403 Forbidden", "403")
        );
        assert_eq!(parse_http_status_code(""), ("", ""));
    }

    #[test]
    fn decodes_chunked_http_body() {
        let body = b"5\r\nhello\r\n6;ext=1\r\n world\r\n0\r\n\r\n";
        assert_eq!(decode_chunked_body(body).unwrap(), b"hello world");
        assert!(decode_chunked_body(b"zz\r\nbad").is_none());
    }

    #[test]
    fn clips_unicode_and_collapses_whitespace() {
        assert_eq!(clip_chars("  hello   world  ", 20), "hello world");
        assert_eq!(clip_chars("一二三四五", 3), "一二三…");
        assert_eq!(clip_chars("   ", 5), "");
    }
}

# AGENTS.md

Engineering conventions for agents and contributors working in `agy-pet`.

## Repository Boundaries

- **Plugin layer** (`plugin.json`, `hooks.json`, `bin/*.mjs`, `sidecars/`, `skills/`): Antigravity hooks, CLI helpers, sidecar panel, and skills.
- **Desktop app** (`tauri-pet/`): Tauri v2 Rust backend (`src/`) + single-file HUD (`ui/index.html`) + macOS voice helper (`voice-helper.swift`).
- Runtime user data lives under `~/.antigravity/` (`pets/`, `pet-config.json`, `run/`). Never read or mutate `~/.antigravity/` in automated tests.

## Rust Standards (`tauri-pet/`)

### Module Structure
- Keep `src/main.rs` a thin binary entrypoint (`#![cfg_attr(...)]` + `desktop_pet::run()`).
- Wire Tauri `Builder`, commands, single-instance lock, and watchdog in `src/lib.rs`.
- Place logic in focused modules by responsibility:
  - `paths.rs`: `~/.antigravity/` paths, `0o700` dir setup, mtime/time helpers (`&Path` parameters).
  - `config.rs`: `AppConfig` schema and atomic temp-file + rename persistence.
  - `pets.rs`: `PetManifest`/`PetEntry`, safe sheet resolution, pet scanning, snapshot/sheet commands.
  - `ipc.rs`: `IpcTracker`, active task merging/pruning, command queue draining, `poll_ipc`.
  - `window.rs`: pointer/monitor bounds, centered resize math, window position/quit commands.
  - `voice.rs`: platform-native speech capture (`macos` / `windows`).
  - `bridge.rs`: loopback-only LS HTTP client, `create_conversation`, `focus_antigravity`.
- Preserve exact Tauri command names and `#[serde(rename_all = "camelCase")]` contracts used by `ui/index.html`.

### Cross-Platform & Safety Invariants
- Gate OS-specific imports and code with `#[cfg(target_os = "macos")]`, `#[cfg(target_os = "windows")]`, or `#[cfg(unix)]` so both macOS and Windows CI builds pass with zero unused-import warnings.
- Use explicit `OpenOptions` flags (e.g., `.truncate(false)` on lock files) and atomic temp-file + rename writes for JSON state/config.
- Maintain security boundaries: reject path traversal and non-`.webp`/`.png` extensions in `pets::resolve_safe_sheet`; allow only loopback HTTP (`localhost`, `127.0.0.1`, `[::1]`) with valid non-zero ports and no CRLF/whitespace in `bridge::validate_loopback_addr`.
- Keep `MAX_ACTIVE_TASKS` in `src/ipc.rs` aligned with the card cap in `ui/index.html`.

### Unit Tests
- Extract pure or `&Path`-parameterized helpers for business logic (config I/O, sheet validation, task pruning/merging, command draining, loopback validation, window geometry) and test them in module-local `#[cfg(test)] mod tests`.
- Isolate filesystem tests in unique directories under `std::env::temp_dir()` and clean them up before returning.

### Verification Gate
Run all three checks from the repo root before finishing any change under `tauri-pet/` — all must pass with zero warnings:

```bash
cargo fmt --manifest-path tauri-pet/Cargo.toml -- --check
cargo clippy --manifest-path tauri-pet/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path tauri-pet/Cargo.toml
```

### Release Artifacts
- `bin/desktop-pet-darwin-arm64` is a prebuilt binary; rebuild and update it only when explicitly requested or cutting a release.

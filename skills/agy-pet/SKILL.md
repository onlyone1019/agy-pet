---
name: agy-pet
description: Control the cross-platform (macOS & Windows) Agy Pet Tauri floating desktop pet (start, stop, list, switch pets in ~/.antigravity/pets/, hide/show). Use when the user asks to open/show/hide/quit the desktop pet, switch pet characters, or adjust pet settings.
---

# Agy Pet (macOS & Windows)

- **Standalone pets directory**: `~/.antigravity/pets/` (compatible with Codex pet packs: `pet.json` + `spritesheet.webp`/`.png`; never reads `~/.codex/pets/`).
- **Standalone config file**: `~/.antigravity/pet-config.json` (default: stationary idle, `autoPatrol: false`).
- **Sidecar settings panel**: Available directly inside Antigravity's right auxiliary pane (`+` -> **Agy Pet**).
- **Cross-platform CLI**: `node ~/.gemini/config/plugins/agy-pet/bin/pet-ctl.mjs` (`start`, `stop`, `status`, `list`, `switch <id>`, `hide`, `show`, `reload`, `state <state> [label]`).

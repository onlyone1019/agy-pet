#!/bin/sh
# Agy Pet installer for macOS & Linux
# Usage:
#   Local clone:  ./install.sh
#   Remote:       AGY_PET_REPO="<owner>/agy-pet" curl -fsSL https://raw.githubusercontent.com/<owner>/agy-pet/main/install.sh | sh

set -e

PLUGIN_DIR="$HOME/.gemini/config/plugins/agy-pet"
PETS_DIR="$HOME/.antigravity/pets"
SCRIPT_DIR=""
if [ -n "${0:-}" ] && [ -f "$0" ]; then
  SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
fi

mkdir -p "$HOME/.gemini/config/plugins" "$PETS_DIR"

OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
RAW_ARCH="$(uname -m)"
case "$RAW_ARCH" in
  arm64|aarch64) ARCH="arm64" ;;
  x86_64|amd64)  ARCH="x64" ;;
  *) echo "Unsupported architecture: $RAW_ARCH" >&2; exit 1 ;;
esac

if [ -f "$PLUGIN_DIR/bin/pet-ctl.mjs" ]; then
  node "$PLUGIN_DIR/bin/pet-ctl.mjs" stop 2>/dev/null || true
  sleep 0.3
fi

if [ -n "$SCRIPT_DIR" ] && [ -f "$SCRIPT_DIR/plugin.json" ]; then
  echo "Installing Agy Pet from local source: $SCRIPT_DIR"
  rm -rf "$PLUGIN_DIR"
  mkdir -p "$PLUGIN_DIR/bin" "$PLUGIN_DIR/sidecars" "$PLUGIN_DIR/skills"
  cp "$SCRIPT_DIR/plugin.json" "$SCRIPT_DIR/hooks.json" "$SCRIPT_DIR/README.md" "$SCRIPT_DIR/LICENSE" "$PLUGIN_DIR/"
  [ -d "$SCRIPT_DIR/assets" ] && cp -r "$SCRIPT_DIR/assets" "$PLUGIN_DIR/"
  [ -d "$SCRIPT_DIR/default-pets" ] && cp -r "$SCRIPT_DIR/default-pets" "$PLUGIN_DIR/"
  cp "$SCRIPT_DIR/bin/pet-hook.mjs" "$SCRIPT_DIR/bin/pet-ctl.mjs" "$SCRIPT_DIR/bin/validate-pet.mjs" "$PLUGIN_DIR/bin/"
  cp -r "$SCRIPT_DIR/sidecars/pet-panel" "$PLUGIN_DIR/sidecars/"
  cp -r "$SCRIPT_DIR/skills/agy-pet" "$PLUGIN_DIR/skills/"
  [ -d "$SCRIPT_DIR/skills/hatch-pet" ] && cp -r "$SCRIPT_DIR/skills/hatch-pet" "$PLUGIN_DIR/skills/"

  BIN_NAME="desktop-pet-${OS}-${ARCH}"
  if [ -f "$SCRIPT_DIR/bin/$BIN_NAME" ]; then
    cp "$SCRIPT_DIR/bin/$BIN_NAME" "$PLUGIN_DIR/bin/$BIN_NAME"
    chmod +x "$PLUGIN_DIR/bin/$BIN_NAME"
  elif [ -f "$SCRIPT_DIR/tauri-pet/target/release/desktop-pet" ]; then
    cp "$SCRIPT_DIR/tauri-pet/target/release/desktop-pet" "$PLUGIN_DIR/bin/$BIN_NAME"
    chmod +x "$PLUGIN_DIR/bin/$BIN_NAME"
  elif command -v cargo >/dev/null 2>&1; then
    echo "Building Tauri binary with cargo (first build may take ~1 min)..."
    (cd "$SCRIPT_DIR/tauri-pet" && cargo build --release)
    cp "$SCRIPT_DIR/tauri-pet/target/release/desktop-pet" "$PLUGIN_DIR/bin/$BIN_NAME"
    chmod +x "$PLUGIN_DIR/bin/$BIN_NAME"
  else
    echo "Warning: No prebuilt binary and cargo not found. Install Rust or download a release build." >&2
  fi

  if [ "$OS" = "darwin" ]; then
    VOICE_APP="$PLUGIN_DIR/bin/AgyPetVoice.app"
    if [ -d "$SCRIPT_DIR/bin/AgyPetVoice-${ARCH}.app" ]; then
      cp -R "$SCRIPT_DIR/bin/AgyPetVoice-${ARCH}.app" "$VOICE_APP"
    elif command -v swiftc >/dev/null 2>&1 && [ -f "$SCRIPT_DIR/tauri-pet/voice-helper.swift" ]; then
      mkdir -p "$VOICE_APP/Contents/MacOS"
      cp "$SCRIPT_DIR/tauri-pet/voice-helper-Info.plist" "$VOICE_APP/Contents/Info.plist"
      swiftc -O -framework AVFoundation -framework Speech \
        "$SCRIPT_DIR/tauri-pet/voice-helper.swift" -o "$VOICE_APP/Contents/MacOS/AgyPetVoice"
      chmod +x "$VOICE_APP/Contents/MacOS/AgyPetVoice"
      codesign --force --deep --sign - "$VOICE_APP" >/dev/null 2>&1 || true
    fi
  fi
else
  if [ "$OS" != "darwin" ]; then
    echo "Prebuilt remote tarballs are currently published for macOS and Windows. On Linux, clone the repo and run ./install.sh with Rust/Cargo installed." >&2
    exit 1
  fi
  REPO="${AGY_PET_REPO:-}"
  if [ -z "$REPO" ]; then
    echo "Error: Set AGY_PET_REPO=<owner>/agy-pet for remote installation." >&2
    exit 1
  fi
  ASSET="agy-pet-${OS}-${ARCH}.tar.gz"
  URL="https://github.com/${REPO}/releases/latest/download/${ASSET}"
  TMP_DIR="$(mktemp -d)"
  trap 'rm -rf "$TMP_DIR"' EXIT
  echo "Downloading ${URL}..."
  curl -fsSL "$URL" -o "$TMP_DIR/$ASSET"
  rm -rf "$PLUGIN_DIR"
  tar -xzf "$TMP_DIR/$ASSET" -C "$HOME/.gemini/config/plugins"
fi

# Provision default mascot pet if ~/.antigravity/pets/ has no pets yet (covers both local & remote installs)
if [ -d "$PLUGIN_DIR/default-pets/agy-spark" ] && [ -z "$(ls -A "$PETS_DIR" 2>/dev/null)" ]; then
  cp -r "$PLUGIN_DIR/default-pets/agy-spark" "$PETS_DIR/agy-spark"
fi

echo ""
echo "Agy Pet installed to: $PLUGIN_DIR"
echo "Standalone pets directory: $PETS_DIR"
echo "Open Antigravity -> right auxiliary pane '+' -> Agy Pet to configure and launch!"

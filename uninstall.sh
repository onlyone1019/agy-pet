#!/bin/sh
set -e
PLUGIN_DIR="$HOME/.gemini/config/plugins/agy-pet"
if [ -f "$PLUGIN_DIR/bin/pet-ctl.mjs" ]; then
  node "$PLUGIN_DIR/bin/pet-ctl.mjs" stop 2>/dev/null || true
fi
rm -rf "$PLUGIN_DIR"
echo "Uninstalled Agy Pet from $PLUGIN_DIR (pets in ~/.antigravity/pets/ were preserved)."

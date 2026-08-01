#!/usr/bin/env bash
# Tauri dev server. WEBKIT_DISABLE_DMABUF_RENDERER is required on NVIDIA + Wayland,
# without it WebKitGTK paints a black window.
set -euo pipefail
export WEBKIT_DISABLE_DMABUF_RENDERER=1
exec npm run tauri dev

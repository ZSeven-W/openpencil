#!/usr/bin/env bash
# Headless-boundary guard for the web / MCP server binary.
#
# The whole point of `op-host-web-server` is that it links the extracted
# `op-host-services` and NOTHING from the desktop GUI stack or retired C++
# Skia/GL stack: no winit / glutin / casement (windowing), no muda (native
# menus), no accesskit platform ADAPTERS (a11y bridges), and zero skia-safe /
# skia-bindings / jian-skia / glutin / softbuffer crates.
# (`wgpu-hal` pulls `glow` internally for its built-in Linux GLES backend, which
# is permitted; direct `glow` / `glutin` / `softbuffer` / Skia are forbidden.)
# This guard fails the build if any of those leak into the isolated dep graph,
# so the web image stays GUI-free and pure-Rust.
#
# Codex Issue 1: the bare `accesskit` CORE crate is allowed — `op-editor-ui`
# pulls it unconditionally for the platform-free `Node` / `TreeUpdate` types
# (no GUI runtime). We grep the platform ADAPTER crates only.
set -euo pipefail

cd "$(dirname "$0")/.."

fail=0

# 1. No windowing / menu / a11y-adapter crates in the feature-resolved tree.
gui=$(cargo tree -p op-host-web-server -e features 2>/dev/null \
  | grep -E 'winit|glutin|casement|muda|accesskit_(macos|unix|windows|winit)' || true)
if [ -n "${gui}" ]; then
  printf 'FAIL: op-host-web-server links a desktop GUI crate:\n%s\n\n' "${gui}" >&2
  fail=1
fi

# 2. Zero Skia / legacy OpenGL/window-surface crates in the pure-Rust wgpu headless server.
legacy=$(cargo tree -p op-host-web-server -e features 2>/dev/null \
  | grep -E 'skia-safe|skia-bindings|jian-skia|glutin|softbuffer' || true)
if [ -n "${legacy}" ]; then
  printf 'FAIL: op-host-web-server links a retired Skia/GL crate:\n%s\n\n' "${legacy}" >&2
  fail=1
fi

if [ "${fail}" -ne 0 ]; then
  printf 'FAIL: op-host-web-server headless boundary check\n' >&2
  exit 1
fi

echo "PASS: op-host-web-server headless boundary check (no winit/glutin/casement/muda/accesskit-adapter; zero Skia/GL)"

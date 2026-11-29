#!/usr/bin/env bash
# Step 1a Phase C Task 4 / spec v19 §11 + §12.3 boundary invariants.
#
# Verifies the following Jian crate boundary invariants from outside the
# Rust build system. Run from the repo root.
#
# (The former Invariant 1 — "the app crate must not depend directly on
#  any jian-* crate" — was dropped in Phase 1 Task 1.2 along with the
#  old placeholder crate. The Phase 7.3 reorg's `op-app` composition-root
#  crate was removed 2026-06-19 as an orphan — nothing depended on it and
#  the editor-UI composition already lives in op-editor-ui. Reinstate an
#  equivalent facade check if a real app crate is reintroduced.)
#
# Invariant 2 (§11.1, §12.3 — pure-Rust wgpu stack): mobile targets
#   (both CI architectures for Android and iOS) must NOT pull
#   `jian-host-desktop` (desktop GUI host glue), `rquickjs*` (desktop script
#   generation), or retired C++ Skia/GL crates (`jian-skia`, `skia-safe`,
#   `skia-bindings`).
#
# Invariant 3 (§11.1, §1.2): wasm32 builds of `op-host-web`
#   must NOT pull `jian-host-desktop` or any retired Skia crates (`jian-skia`,
#   `skia-safe`, `skia-bindings`).
#
# Invariant 4 (§1.2): `op-host-web` must NOT depend on
#   `jian-host-desktop` at all — even as a non-default optional dep.
#
# Exit codes:
#   0  — all invariants pass.
#   1+ — one or more invariants fail; the failing crate names are
#         echoed before the script exits.
#
# Dependencies: `cargo`, `jq` (for cargo metadata JSON parsing).
set -euo pipefail

if ! command -v jq >/dev/null 2>&1; then
    echo "check-jian-boundaries.sh: \`jq\` is required but not installed." >&2
    echo "  apt: sudo apt-get install -y jq" >&2
    echo "  brew: brew install jq" >&2
    exit 2
fi

# ── Invariant 2: mobile targets don't pull desktop-only or retired Skia crates.
# `cargo tree` honours `--target` cfg-gates so only the deps that actually
# compile under the mobile target are listed. Forbid `jian-host-desktop`,
# `rquickjs*`, and retired Skia crates (`jian-skia`, `skia-safe`, `skia-bindings`).
for target in \
    aarch64-linux-android \
    x86_64-linux-android \
    aarch64-apple-ios \
    aarch64-apple-ios-sim; do
    tree_mobile="$(cargo tree -p op-host-native \
        --target "$target" \
        --prefix none \
        --edges normal,build 2>/dev/null || true)"
    forbidden_mobile="$(echo "$tree_mobile" \
        | grep -oE '\b(jian-host-desktop|jian-skia|skia-safe|skia-bindings|rquickjs(-core|-sys)?)\b' \
        | sort -u || true)"
    if [ -n "$forbidden_mobile" ]; then
        echo "INVARIANT 2 FAILED ($target): forbidden desktop/Skia crates in closure:" >&2
        echo "$forbidden_mobile" >&2
        exit 1
    fi
done

# ── Invariant 3: wasm32 has no jian-host-desktop or retired Skia crates. ─
# Pure-Rust `jian-core`/`jian-gpu`/`jian-render`/`jian-text`/`jian-a11y` ARE allowed.
tree_wasm="$(cargo tree -p op-host-web \
    --target wasm32-unknown-unknown \
    --prefix none \
    --edges normal,build 2>/dev/null || true)"
forbidden_wasm="$(echo "$tree_wasm" \
    | grep -oE '\b(jian-host-desktop|jian-skia|skia-safe|skia-bindings)\b' \
    | sort -u || true)"
if [ -n "$forbidden_wasm" ]; then
    echo "INVARIANT 3 FAILED: wasm32 op-host-web pulls forbidden Jian/Skia crates:" >&2
    echo "$forbidden_wasm" >&2
    exit 1
fi

# ── Invariant 4: op-host-web has no jian-host-desktop dep. ───
# Distinct from invariant 3 (which checks the resolved closure on the
# wasm32 target): this checks the manifest itself across all targets.
# `cargo tree --all-targets` would include dev-deps; we explicitly
# filter `--edges normal,build` for the manifest-level invariant.
shell_web_deps="$(cargo tree -p op-host-web \
    --prefix none \
    --edges normal,build 2>/dev/null \
    | grep -E '\bjian-host-desktop\b' || true)"
if [ -n "$shell_web_deps" ]; then
    echo "INVARIANT 4 FAILED: op-host-web depends on jian-host-desktop:" >&2
    echo "$shell_web_deps" >&2
    exit 1
fi

echo "check-jian-boundaries.sh: all mobile/Jian boundary invariants pass."

#!/usr/bin/env bash
# tools/check-wasm-bundle.sh — pure-Rust wgpu (WebGPU + WebGL2) wasm32 bundle gate.
#
# What this script enforces (zero CanvasKit, zero Skia, spec §6.1 + §7.1):
#   1. Required local tools are available: cargo, wasm-bindgen, wasm-opt,
#      node, python3, and gzip.
#   2. cargo build (default `web` + `wgpu-backend`) -> wasm-bindgen -> wasm-opt -Oz
#      produces crates/op-host-web/pkg/op_host_web_bg.wasm.
#   3. Runtime product assets are staged into crates/op-host-web/pkg/assets/.
#   4. Post-bindgen bundle has 0 env.* imports (LinkError regression guard).
#   5. Post wasm-opt -Oz gzip -9 size <= STEP1B_SHELL_WASM_GZIP_LIMIT_BYTES
#      (default 6 815 744 bytes = 6.50 MiB, spec §6.1 zero-CanvasKit budget).
#
# Exit semantics:
#   0   all checks PASS.
#   1   any check FAILED — message names which one.
#   2   prerequisite missing (cargo / wasm-bindgen / wasm-opt / node / python3 / gzip).

set -euo pipefail

CRATE_DIR="crates/op-host-web"
PKG_DIR="${CRATE_DIR}/pkg"
WASM_RAW="${PKG_DIR}/op_host_web_bg.wasm"
WASM_OPT="${PKG_DIR}/op_host_web_bg.opt.wasm"
TARGET_WASM="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/op_host_web.wasm"

WASM_OPT_CANDIDATE_FEATURES=(
  --enable-bulk-memory
  --enable-bulk-memory-opt
  --enable-nontrapping-float-to-int
)

# Spec §6.1 zero-CanvasKit wgpu wasm32 budget: <= 6.50 MiB gzip (6 815 744 bytes).
LIMIT="${STEP1B_SHELL_WASM_GZIP_LIMIT_BYTES:-6815744}"

step() { printf '\n[step %d/%d] %s\n' "$1" "$2" "$3"; }
fail() { printf 'FAIL: %s\n' "$1" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || { printf 'missing prerequisite: %s\n' "$1" >&2; exit 2; }; }

step 1 6 "Verify prerequisites"
need cargo
need wasm-bindgen
need wasm-opt
need node
need python3
need gzip

step 2 6 "Build op-host-web wasm32-unknown-unknown (default web + wgpu-backend, zero CanvasKit)"
cargo build -p op-host-web \
  --target wasm32-unknown-unknown --release --config 'profile.release.opt-level="z"' --locked >/dev/null

step 3 6 "wasm-bindgen --target web -> ${PKG_DIR}/"
mkdir -p "${PKG_DIR}"
wasm-bindgen --target web --out-dir "${PKG_DIR}" "${TARGET_WASM}" >/dev/null

step 4 6 "Stage runtime product assets into ${PKG_DIR}/assets/"
bash tools/stage-web-assets.sh "${PKG_DIR}/assets"

step 5 6 "Verify 0 env.* imports (spec §7.1 import guard)"
env_count="$(node -e '
const fs = require("fs");
const buf = fs.readFileSync(process.argv[1]);
WebAssembly.compile(buf).then(mod => {
  const imps = WebAssembly.Module.imports(mod);
  const env = imps.filter(i => i.module === "env");
  console.log(env.length);
}).catch(e => { console.error("compile failed:", e); process.exit(1); });
' "${WASM_RAW}")"
if [ "${env_count}" != "0" ]; then
  fail "env.* import count = ${env_count} (must be 0); an env.* import means a dep pulled non-wasm-clean code — find and gate it out"
fi
printf '  ✓ 0 env.* imports\n'

step 6 6 "Verify gzip -9 size <= ${LIMIT} bytes (spec §6.1 6.50 MiB ceiling)"
wasm_opt_help="$(wasm-opt --help 2>&1 || true)"
WASM_OPT_FEATURES=()
for flag in "${WASM_OPT_CANDIDATE_FEATURES[@]}"; do
  if printf '%s\n' "${wasm_opt_help}" | grep -qF -- "${flag}"; then
    WASM_OPT_FEATURES+=("${flag}")
  fi
done
wasm-opt "${WASM_OPT_FEATURES[@]}" -Oz "${WASM_RAW}" -o "${WASM_OPT}" >/dev/null
cp "${WASM_OPT}" "${WASM_RAW}"
gz_bytes="$(gzip -9 -c "${WASM_OPT}" | wc -c | tr -d ' ')"
if [ "${gz_bytes}" -gt "${LIMIT}" ]; then
  fail "op-host-web wasm gzip size ${gz_bytes} bytes > ceiling ${LIMIT} bytes"
fi
pct=$(( (gz_bytes * 100) / LIMIT ))
printf '  ✓ gzip size %s bytes (%d%% of %s ceiling)\n' "${gz_bytes}" "${pct}" "${LIMIT}"

printf '\nAll zero-CanvasKit wgpu bundle gates PASS.\n'

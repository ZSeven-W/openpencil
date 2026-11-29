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
#   6. Initial UI Latin font subset (Roboto-Regular.ttf) <=
#      STEP1B_UI_FONT_SUBSET_LIMIT_BYTES (default 153 600 bytes = 150 KiB,
#      spec §4.5.3) and combined first-load download <= 6.90 MiB (spec §6.1).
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
# Spec §4.5.3 initial UI Latin font subset budget: <= 150 KiB (153 600 bytes).
UI_FONT_LIMIT="${STEP1B_UI_FONT_SUBSET_LIMIT_BYTES:-153600}"
# Spec §6.1 combined first-load download budget (wasm gzip + initial UI font): <= 6.90 MiB.
FIRST_LOAD_LIMIT="${STEP1B_FIRST_LOAD_LIMIT_BYTES:-7235174}"
UI_FONT_FILE="${PKG_DIR}/assets/fonts/Roboto-Regular.ttf"

step() { printf '\n[step %d/%d] %s\n' "$1" "$2" "$3"; }
fail() { printf 'FAIL: %s\n' "$1" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || { printf 'missing prerequisite: %s\n' "$1" >&2; exit 2; }; }

step 1 7 "Verify prerequisites"
need cargo
need wasm-bindgen
need wasm-opt
need node
need python3
need gzip

step 2 7 "Build op-host-web wasm32-unknown-unknown (default web + wgpu-backend, zero CanvasKit)"
cargo build -p op-host-web \
  --target wasm32-unknown-unknown --release --config 'profile.release.opt-level="z"' --locked >/dev/null

step 3 7 "wasm-bindgen --target web -> ${PKG_DIR}/"
mkdir -p "${PKG_DIR}"
wasm-bindgen --target web --out-dir "${PKG_DIR}" "${TARGET_WASM}" >/dev/null

step 4 7 "Stage runtime product assets into ${PKG_DIR}/assets/"
bash tools/stage-web-assets.sh "${PKG_DIR}/assets"

step 5 7 "Verify 0 env.* imports (spec §7.1 import guard)"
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

step 6 7 "Verify gzip -9 size <= ${LIMIT} bytes (spec §6.1 6.50 MiB ceiling)"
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

step 7 7 "Verify initial UI Latin font subset <= ${UI_FONT_LIMIT} bytes (spec §4.5.3 150 KiB budget)"
if [ ! -f "${UI_FONT_FILE}" ]; then
  fail "missing staged initial UI Latin font ${UI_FONT_FILE}"
fi
ui_font_bytes="$(wc -c < "${UI_FONT_FILE}" | tr -d ' ')"
if [ "${ui_font_bytes}" -gt "${UI_FONT_LIMIT}" ]; then
  fail "initial UI font ${UI_FONT_FILE} is ${ui_font_bytes} bytes > ${UI_FONT_LIMIT} bytes (150 KiB budget)"
fi
ui_font_pct=$(( (ui_font_bytes * 100) / UI_FONT_LIMIT ))
first_load_bytes=$(( gz_bytes + ui_font_bytes ))
if [ "${first_load_bytes}" -gt "${FIRST_LOAD_LIMIT}" ]; then
  fail "combined first-load download ${first_load_bytes} bytes > ceiling ${FIRST_LOAD_LIMIT} bytes (6.90 MiB)"
fi
printf '  ✓ initial UI font %s bytes (%d%% of %s budget)\n' "${ui_font_bytes}" "${ui_font_pct}" "${UI_FONT_LIMIT}"
printf '  ✓ combined first-load (wasm gzip + UI font): %s bytes (<= %s ceiling)\n' "${first_load_bytes}" "${FIRST_LOAD_LIMIT}"

printf '\nAll zero-CanvasKit wgpu bundle & font-budget gates PASS.\n'

#!/usr/bin/env bash
# crates/op-web-sdk/tools/build-wasm.sh — cargo + wasm-bindgen + wasm-opt
# build + bundle gate for op-web-sdk (pure-Rust wgpu: WebGPU + WebGL2, zero CanvasKit).
#
# What this script does:
#   1. Verify prerequisites: cargo, wasm-bindgen, wasm-opt, node, gzip.
#   2. cargo build -p op-web-sdk --target wasm32-unknown-unknown --release --locked
#      (default features enable pure-Rust `wgpu-backend`, zero Skia / zero CanvasKit).
#   3. wasm-bindgen --target web -> crates/op-web-sdk/pkg/
#   4. Assert 0 env.* imports in the raw bindgen wasm (LinkError guard).
#   5. wasm-opt -Oz + gzip size <= OP_WEB_SDK_WASM_GZIP_LIMIT_BYTES
#      (default 6 815 744 bytes = 6.50 MiB).
#
# Exit semantics:
#   0   all checks PASS.
#   1   any check FAILED — message names which one.
#   2   prerequisite missing.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"

CRATE_DIR="${WORKSPACE_ROOT}/crates/op-web-sdk"
PKG_DIR="${CRATE_DIR}/pkg"
WASM_RAW="${PKG_DIR}/op_web_sdk_bg.wasm"
WASM_OPT="${PKG_DIR}/op_web_sdk_bg.opt.wasm"
TARGET_DIR="${CARGO_TARGET_DIR:-${WORKSPACE_ROOT}/target}"
TARGET_WASM="${TARGET_DIR}/wasm32-unknown-unknown/release/op_web_sdk.wasm"

WASM_OPT_CANDIDATE_FEATURES=(
  --enable-bulk-memory
  --enable-bulk-memory-opt
  --enable-nontrapping-float-to-int
)

# 6.50 MiB gzip ceiling (spec §6.1). Override via OP_WEB_SDK_WASM_GZIP_LIMIT_BYTES.
LIMIT="${OP_WEB_SDK_WASM_GZIP_LIMIT_BYTES:-6815744}"

step() { printf '\n[step %d/%d] %s\n' "$1" "$2" "$3"; }
fail() { printf 'FAIL: %s\n' "$1" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || { printf 'missing prerequisite: %s\n' "$1" >&2; exit 2; }; }

step 1 5 "Verify prerequisites"
need cargo
need wasm-bindgen
need wasm-opt
need node
need gzip

step 2 5 "cargo build -p op-web-sdk --target wasm32-unknown-unknown --release --locked (default wgpu-backend)"
cd "${WORKSPACE_ROOT}"
cargo build -p op-web-sdk \
  --target wasm32-unknown-unknown \
  --release \
  --config 'profile.release.opt-level="z"' \
  --locked

step 3 5 "wasm-bindgen --target web -> ${PKG_DIR}/"
mkdir -p "${PKG_DIR}"
wasm-bindgen --target web --out-dir "${PKG_DIR}" "${TARGET_WASM}"

step 4 5 "Verify 0 env.* imports (LinkError guard)"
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
  fail "env.* import count = ${env_count} (must be 0); a dep pulled non-wasm-clean code — find and gate it out"
fi
printf '  ✓ 0 env.* imports\n'

step 5 5 "wasm-opt -Oz + gzip size <= ${LIMIT} bytes"
wasm_opt_help="$(wasm-opt --help 2>&1 || true)"
WASM_OPT_FEATURES=()
for flag in "${WASM_OPT_CANDIDATE_FEATURES[@]}"; do
  if printf '%s\n' "${wasm_opt_help}" | grep -qF -- "${flag}"; then
    WASM_OPT_FEATURES+=("${flag}")
  fi
done
wasm-opt "${WASM_OPT_FEATURES[@]}" -Oz "${WASM_RAW}" -o "${WASM_OPT}"
cp "${WASM_OPT}" "${WASM_RAW}"
gz_bytes="$(gzip -9 -c "${WASM_OPT}" | wc -c | tr -d ' ')"
if [ "${gz_bytes}" -gt "${LIMIT}" ]; then
  fail "op-web-sdk wasm gzip size ${gz_bytes} bytes > ceiling ${LIMIT} bytes"
fi
pct=$(( (gz_bytes * 100) / LIMIT ))
printf '  ✓ gzip size %s bytes (%d%% of %s ceiling)\n' "${gz_bytes}" "${pct}" "${LIMIT}"

printf '\nAll op-web-sdk wgpu bundle gates PASS.\n'
printf 'Output: %s/\n' "${PKG_DIR}"

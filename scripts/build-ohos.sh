#!/usr/bin/env bash
# Build the OpenHarmony engine module (`libopenpencil.so`) from op-engine-napi.
#
# Usage:
#   OHOS_NDK_HOME=/path/to/openharmony scripts/build-ohos.sh [extra cargo args]
#
# Environment:
#   OHOS_NDK_HOME   REQUIRED. The OpenHarmony SDK toolchain root. Either the
#                   `native` directory or its parent works — this script probes
#                   both layouts for the sysroot, e.g.
#                   ~/command-line-tools/sdk/default/openharmony
#   OHOS_TARGET     Rust target triple. Default aarch64-unknown-linux-ohos;
#                   x86_64-unknown-linux-ohos is the emulator lane.
#   OHOS_FEATURES   Cargo features. Default "editor" (default `wgpu-backend` + editor).
#   OHOS_PROFILE    "release" (default) or "debug".
#
# Pure-Rust wgpu + jian-render + jian-text + jian-platform + jian-a11y build
# (zero Skia / zero skia-bindings / zero GL).
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_root"

target="${OHOS_TARGET:-aarch64-unknown-linux-ohos}"
features="${OHOS_FEATURES:-editor}"
profile="${OHOS_PROFILE:-release}"

# ---- 1. Toolchain preconditions -----------------------------------------

if [[ -z "${OHOS_NDK_HOME:-}" ]]; then
  cat >&2 <<'MSG'
build-ohos.sh: OHOS_NDK_HOME is not set.

Install the OpenHarmony command-line tools, then point OHOS_NDK_HOME at the
SDK's toolchain root (the directory CONTAINING `native/`):

  export OHOS_NDK_HOME="$HOME/command-line-tools/sdk/default/openharmony"
MSG
  exit 1
fi

if [[ -d "$OHOS_NDK_HOME/native/sysroot" ]]; then
  ndk_root="$OHOS_NDK_HOME/native"
elif [[ -d "$OHOS_NDK_HOME/sysroot" ]]; then
  ndk_root="$OHOS_NDK_HOME"
else
  echo "build-ohos.sh: no sysroot under \$OHOS_NDK_HOME ($OHOS_NDK_HOME)" >&2
  exit 1
fi
llvm_bin="$ndk_root/llvm/bin"

for tool in clang clang++ llvm-ar llvm-ranlib; do
  if [[ ! -x "$llvm_bin/$tool" ]]; then
    echo "build-ohos.sh: $llvm_bin/$tool not found" >&2
    exit 1
  fi
done

rustup target add "$target"

# ---- 2. Cross-compilation environment ------------------------------------

case "$target" in
  aarch64-unknown-linux-ohos)
    clang_target="aarch64-linux-ohos"
    hap_abi="arm64-v8a"
    ;;
  x86_64-unknown-linux-ohos)
    clang_target="x86_64-linux-ohos"
    hap_abi="x86_64"
    ;;
  armv7-unknown-linux-ohos)
    clang_target="arm-linux-ohos"
    hap_abi="armeabi-v7a"
    ;;
  *)
    echo "build-ohos.sh: unsupported target '$target'" >&2
    exit 1
    ;;
esac

# The `cc` crate keys on the UNDERSCORED target triple.
env_target="${target//-/_}"
env_target_upper="$(echo "$env_target" | tr '[:lower:]' '[:upper:]')"

export CC="$llvm_bin/clang --target=$clang_target --sysroot=$ndk_root/sysroot"
export CXX="$llvm_bin/clang++ --target=$clang_target --sysroot=$ndk_root/sysroot"
export AR="$llvm_bin/llvm-ar"
export RANLIB="$llvm_bin/llvm-ranlib"
export "CC_${env_target}=$CC"
export "CXX_${env_target}=$CXX"
export "AR_${env_target}=$AR"
export "CFLAGS_${env_target}=--target=$clang_target --sysroot=$ndk_root/sysroot"
export "CXXFLAGS_${env_target}=--target=$clang_target --sysroot=$ndk_root/sysroot"
# rquickjs-sys (QuickJS behind op-mcp's `script` feature, pulled in by the
# editor's design pipeline) generates its FFI bindings at build time on OHOS
# (`bindgen` feature — no pregenerated bindings exist for these triples).
# bindgen's libclang does not read CC/CFLAGS, so hand it the target + sysroot
# explicitly or it parses quickjs headers against the HOST sysroot.
export "BINDGEN_EXTRA_CLANG_ARGS_${env_target}=--target=$clang_target --sysroot=$ndk_root/sysroot"

# Absolute linker override so the build works from any cwd (the repo's
# .cargo/config.toml carries a repo-root-relative fallback).
export "CARGO_TARGET_${env_target_upper}_LINKER=$repo_root/scripts/ohos/ohos-clang.sh"
export OHOS_CLANG_TARGET="$clang_target"
export ohos_sdk_native="$ndk_root"

# ---- 3. Build ------------------------------------------------------------

# Built as one never-empty array: macOS still ships bash 3.2, where expanding
# an EMPTY array under `set -u` aborts the script.
# A dev op-auth archive additionally needs the bridge's dev-prebuilt feature.
if [ -n "${OPENPENCIL_DEV_OP_AUTH_ARCHIVE:-}" ]; then
  features="$features,mobile-auth-dev"
fi
cargo_args=(build -p op-engine-napi --target "$target" --features "$features")
if [[ "$profile" == "release" ]]; then
  cargo_args+=(--release)
fi

set -x
cargo "${cargo_args[@]}" "$@"
set +x

artifact="target/$target/$profile/libopenpencil.so"
if [[ ! -s "$artifact" ]]; then
  echo "build-ohos.sh: expected $artifact but it is missing" >&2
  exit 1
fi

# NAPI names are registered from string literals rather than exported ELF
# symbols. Refuse to replace the HAP payload unless the just-built module
# contains the mobile import and render-free background entry points. This
# catches an accidentally stale crate/build graph before it reaches hvigor.
required_napi_exports=(editorImportImageOrSvg editorAttachChatImage hasBackgroundWork backgroundTick editorPressAt editorMoveAt editorReleaseAt editorCancelGestureAt)
for export_name in "${required_napi_exports[@]}"; do
  if ! LC_ALL=C grep -a -F -q "$export_name" "$artifact"; then
    echo "build-ohos.sh: $artifact is missing NAPI export marker '$export_name'" >&2
    exit 1
  fi
done

# Install through a temporary file in the destination directory, then rename
# it into place. A failed build, validation, or copy therefore leaves the
# previously packaged library untouched, while the final rename is atomic on
# the destination filesystem.
install_dir="$repo_root/packaging/harmony/entry/libs/$hap_abi"
install_path="$install_dir/libopenpencil.so"
mkdir -p "$install_dir"
install_tmp="$(mktemp "$install_dir/.libopenpencil.so.tmp.XXXXXX")"
cleanup_install() {
  rm -f "$install_tmp"
}
trap cleanup_install EXIT HUP INT TERM
cp "$artifact" "$install_tmp"
chmod 0755 "$install_tmp"
mv -f "$install_tmp" "$install_path"
trap - EXIT HUP INT TERM

echo
echo "built: $artifact"
echo "installed atomically: $install_path"

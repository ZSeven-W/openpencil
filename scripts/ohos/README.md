# OpenHarmony cross-compilation

Toolchain plumbing for `crates/op-engine-napi` → `libopenpencil.so`, the
pure-Rust `wgpu` (Vulkan/GLES) + `jian-render` + `jian-text` + `jian-platform` +
`jian-a11y` native module loaded by the ArkTS app in `packaging/harmony`
(zero C++ Skia, zero `skia-bindings`, zero legacy GL).

| File | Role |
| --- | --- |
| `ohos-clang.sh` | The NDK clang/clang++ wrapper: adds `--target` + `--sysroot` and execs the real driver. |
| `ohos-clang-aarch64.sh` / `ohos-clang-x86_64.sh` | Per-triple linker drivers referenced by `.cargo/config.toml`. |
| `../build-ohos.sh` | The supported build entry point. |

```sh
export OHOS_NDK_HOME="$HOME/command-line-tools/sdk/default/openharmony"
scripts/build-ohos.sh                       # aarch64, release, --features editor (default wgpu-backend)
OHOS_TARGET=x86_64-unknown-linux-ohos scripts/build-ohos.sh   # emulator lane
```

On success the script verifies the NAPI registration markers required by the
current ArkTS shell, copies through a temporary file in the destination
directory, and atomically installs to the ABI-matched HAP payload:

| Rust target | HAP payload |
| --- | --- |
| `aarch64-unknown-linux-ohos` | `packaging/harmony/entry/libs/arm64-v8a/libopenpencil.so` |
| `x86_64-unknown-linux-ohos` | `packaging/harmony/entry/libs/x86_64/libopenpencil.so` |
| `armv7-unknown-linux-ohos` | `packaging/harmony/entry/libs/armeabi-v7a/libopenpencil.so` |

Build, marker, and copy failures leave the previous payload untouched. Before
assembling a HAP, run `ruby packaging/harmony/Tests/HarmonyProjectContractTests.rb`:
it reads the packaged ELF and fails closed if required NAPI registration markers
(`editorImportImageOrSvg`, `hasBackgroundWork`, `backgroundTick`, IME/a11y/template
hooks, etc.) are missing.

## Where `OHOS_NDK_HOME` should point

The OpenHarmony SDK lays the toolchain out as `<sdk>/openharmony/native/{llvm,sysroot}`.
**Point `OHOS_NDK_HOME` at the directory containing `native/`** (e.g.
`/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony`). Both
`ohos-clang.sh` and `build-ohos.sh` also accept `OHOS_NDK_HOME` pointing
directly at `native/` — they probe for whichever level holds `sysroot` and
export `ohos_sdk_native` to that resolved directory.

## Pure-Rust `wgpu` surface & cross-compilation notes

All C++ Skia / `skia-bindings` / GN / Ninja build steps have been retired:

* **`wgpu-backend` (default)** uses `jian-gpu` + `jian-render` + `jian-text` +
  `jian-platform` + `jian-a11y` directly over OpenHarmony's `OHNativeWindow`
  surface handle (`XComponent` -> `raw-window-handle` `OhosNdkWindowHandle`).
* **`CC_<triple>` / `CXX_<triple>` / `AR_<triple>`** point the `cc` crate and
  `rquickjs-sys` `bindgen` at the OHOS NDK clang + musl sysroot
  (`BINDGEN_EXTRA_CLANG_ARGS_<triple>="--target=<clang_target> --sysroot=<sysroot>"`).
* **Externalized scene templates**: `op-editor-core` disables its
  `embedded-templates` `.rodata` embed on `target_env = "ohos"`. The 96 shipped
  `.op` templates live in `packaging/harmony/entry/src/main/resources/rawfile/scene_templates/`
  and are registered on demand via `registerSceneTemplate` / `op_register_scene_template`.
* **Runtime dynamic links (`DT_NEEDED`)**: the stripped `aarch64-unknown-linux-ohos`
  `libopenpencil.so` links ONLY `[libhilog_ndk.z.so, libace_ndk.z.so, libace_napi.z.so, libc.so]`
  with zero Skia symbols and zero C++ runtime dependency.

## Cross-build verification status

* **`aarch64-unknown-linux-ohos` (`--release --features editor`)**: verified
  end-to-end on macOS with DevEco Studio's OpenHarmony Native SDK, producing a
  stripped `libopenpencil.so` installed into
  `packaging/harmony/entry/libs/arm64-v8a/libopenpencil.so` and passing
  `ruby packaging/harmony/Tests/HarmonyProjectContractTests.rb`.
* **On-device ArkTS smoke**: requires a HarmonyOS 5.0.0(12)+ device or emulator
  with the matching ArkTS/Toolchains/Native SDK components installed in DevEco Studio.
* **`x86_64-unknown-linux-ohos`**: wired for the emulator lane via `OHOS_TARGET=x86_64-unknown-linux-ohos`.

//! Web host font-bundling and pure-Rust `jian-text` integration checks.

#[test]
fn web_host_does_not_bundle_fallback_font_files() {
    let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let bundled_fonts = if assets_dir.exists() {
        std::fs::read_dir(&assets_dir)
            .expect("assets dir is readable")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| matches!(ext, "ttf" | "otf" | "woff" | "woff2"))
                    .unwrap_or(false)
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    assert!(
        bundled_fonts.is_empty(),
        "web host must not bundle raw font files inside crates/op-host-web/assets: {bundled_fonts:?}"
    );
}

#[test]
fn wgpu_backend_uses_pure_rust_jian_text_without_canvaskit_bridge() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(
        !manifest_dir.join("src/op_ck_bridge.js").exists(),
        "retired CanvasKit JS bridge must not exist"
    );
    assert!(
        !manifest_dir.join("assets/canvaskit").exists(),
        "retired CanvasKit WASM assets must not exist"
    );

    let backend_src =
        std::fs::read_to_string(manifest_dir.join("src/wgpu_backend.rs")).expect("wgpu_backend.rs");
    assert!(
        backend_src.contains("JianTextEngine::bundled_with_registered_fallback()"),
        "wasm32 WgpuWebBackend must use only registered fonts, with those fonts backing the \
         generic fallbacks (the browser has no platform fallback for jian-text)"
    );
    assert!(
        backend_src.contains("pub fn register_bundled_font(")
            && backend_src.contains("pub fn register_system_font(")
            && backend_src.contains("pub fn register_imported_font("),
        "WgpuWebBackend must expose runtime font registration for bundled, system, and imported faces"
    );
}

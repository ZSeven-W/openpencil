//! Pure-Rust `WgpuWebBackend` font registration and measurement contract tests.

#[cfg(all(feature = "wgpu-backend", not(target_arch = "wasm32")))]
#[test]
fn wgpu_backend_measures_latin_and_cjk_text_with_pure_rust_jian_text() {
    use op_editor_ui::RenderBackend;
    use op_host_web::wgpu_backend::WgpuWebBackend;

    let mut backend = WgpuWebBackend::new_headless(1.0, 240, 120).expect("headless wgpu");
    let latin_w = backend.measure_text("Hello OpenPencil", 16.0);
    let cjk_w = backend.measure_text("你好世界", 16.0);
    let bold_w = backend.measure_text_styled("OpenPencil", 16.0, 700, false);
    let ascent = backend.text_ascent(16.0, 400);

    assert!(
        latin_w > 40.0,
        "expected positive Latin width, got {latin_w}"
    );
    assert!(cjk_w > 20.0, "expected positive CJK width, got {cjk_w}");
    assert!(bold_w > 30.0, "expected positive bold width, got {bold_w}");
    assert!(ascent > 8.0 && ascent < 24.0, "unexpected ascent: {ascent}");
}

#[cfg(all(feature = "wgpu-backend", not(target_arch = "wasm32")))]
#[test]
fn wgpu_backend_tracks_imported_font_families_and_rejects_empty_bytes() {
    use op_host_web::wgpu_backend::WgpuWebBackend;

    let mut backend = WgpuWebBackend::new_headless(1.0, 128, 128).expect("headless wgpu");
    assert!(!backend.register_system_font("Inter", &[]));
    assert!(!backend.register_bundled_font("Inter", &[]));
    assert!(!backend.register_imported_font("", &[1, 2, 3]));
    assert!(!backend.register_imported_font("CustomSans", &[]));
    assert!(backend
        .register_imported_font_from_bytes(b"not a font")
        .is_none());

    assert!(backend.register_imported_font("CustomSans", b"stub-face-bytes"));
    assert_eq!(
        backend.imported_family_list(),
        vec!["CustomSans".to_string()]
    );
    backend.remove_imported_font("CustomSans");
    assert!(backend.imported_family_list().is_empty());
}

//! Contract coverage for the pure-Rust `WgpuWebBackend` image decode & draw path.

use std::fs;
use std::path::PathBuf;

fn source(path: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
}

#[test]
fn wgpu_painter_exposes_image_and_thumbnail_hooks_without_js_cache() {
    let painter = source("src/wgpu_backend/painter.rs");
    let backend = source("src/wgpu_backend.rs");

    for marker in [
        "fn draw_image(",
        "fn draw_image_with_mode(",
        "fn draw_image_with_options(",
        "fn draw_image_with_options_and_transform(",
        "fn draw_image_thumb(",
    ] {
        assert!(
            painter.contains(marker),
            "WgpuWebBackend RenderBackend impl must preserve `{marker}`"
        );
    }
    assert!(
        backend.contains("pub fn drain_pending_decodes("),
        "WgpuWebBackend must expose drain_pending_decodes for shared shell callers"
    );
    assert!(
        !PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("src/op_ck_image_cache.js")
            .exists(),
        "retired CanvasKit JS image cache must be removed"
    );
}

#[cfg(all(feature = "wgpu-backend", not(target_arch = "wasm32")))]
#[test]
fn wgpu_backend_draws_encoded_png_and_survives_corrupt_thumbnail_bytes() {
    use op_editor_ui::{Color, Rect, RenderBackend};
    use op_host_web::wgpu_backend::WgpuWebBackend;

    // Minimal valid 2x2 solid magenta (#E628C8) RGBA PNG.
    const MAGENTA_2X2_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x08, 0x06, 0x00, 0x00, 0x00, 0x72,
        0xB6, 0x0D, 0x24, 0x00, 0x00, 0x00, 0x11, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x78,
        0xA6, 0x71, 0xE2, 0x3F, 0x08, 0x33, 0xC0, 0x18, 0x00, 0x64, 0x30, 0x0B, 0x55, 0x75, 0xFA,
        0x72, 0x8D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    let mut backend = WgpuWebBackend::new_headless(1.0, 96, 64).expect("headless wgpu");
    backend.begin_frame();
    backend.fill_rect(Rect::xywh(0.0, 0.0, 96.0, 64.0), Color::rgb_u8(16, 18, 24));
    backend.draw_image(Rect::xywh(8.0, 8.0, 32.0, 32.0), 9001, MAGENTA_2X2_PNG);
    // Corrupt thumbnail bytes must never panic or poison the frame.
    backend.draw_image_thumb(
        Rect::xywh(48.0, 8.0, 32.0, 32.0),
        9002,
        b"corrupt-jpeg-bytes",
    );
    backend.end_frame();

    assert!(
        backend.last_error().is_none(),
        "err={:?}",
        backend.last_error()
    );
    let pixels = backend.readback_offscreen_rgba8().expect("rgba8 readback");
    let i = ((24 * 96 + 24) * 4) as usize;
    assert!(
        pixels[i] > 200 && pixels[i + 1] < 65 && pixels[i + 2] > 175,
        "expected magenta image pixel at (24,24), got {:?}",
        &pixels[i..i + 4]
    );
}

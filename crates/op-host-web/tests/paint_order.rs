//! Editor paint-order invariants and pure-Rust `WgpuWebBackend` rendering contracts.

#[test]
fn canvas_paints_before_property_panel_overlays() {
    let source = std::fs::read_to_string(format!(
        "{}/src/widget_host/paint.rs",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("paint source is readable");

    let canvas = source
        .find("canvas_paint_scene::paint_editor_canvas(")
        .expect("canvas paint block marker exists");
    let property = source
        .find("PropertyPanel::for_selection")
        .expect("property panel paint block marker exists");

    assert!(
        canvas < property,
        "PropertyPanel must paint after CanvasViewport so popovers extending into the canvas are not covered"
    );
}

#[test]
fn image_fill_popover_paints_above_status_bar() {
    let source = std::fs::read_to_string(format!(
        "{}/src/widget_host/paint.rs",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("paint source is readable");

    let status = source
        .find("StatusBar::for_editor")
        .expect("status paint block marker exists");
    let overlays = source
        .find("PropertyPanel overlays")
        .expect("property overlay paint block marker exists");

    assert!(
        status < overlays,
        "image-fill popover must paint after StatusBar so the zoom pill cannot cover adjustment rows"
    );
}

#[test]
fn wgpu_painter_overrides_clips_svg_paths_blends_and_text_metrics() {
    let painter = std::fs::read_to_string(format!(
        "{}/src/wgpu_backend/painter.rs",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("wgpu painter source is readable");

    for marker in [
        "fn clip_rect(",
        "fn clip_round_rect(",
        "fn clip_round_rect_per_corner(",
        "fn fill_svg_path_in_rect(",
        "fn stroke_svg_path_in_rect(",
        "fn fill_svg_path_in_rect_linear_gradient(",
        "fn fill_svg_path_in_rect_radial_gradient(",
        "fn fill_inner_shadow_svg_path(",
        "fn draw_image_with_options_and_transform(",
        "fn measure_text_styled(",
        "fn text_ascent(",
        "fn push_blend_layer(",
        "fn push_backdrop_blur_layer(",
    ] {
        assert!(
            painter.contains(marker),
            "WgpuWebBackend RenderBackend impl must override `{marker}`"
        );
    }
}

#[cfg(all(feature = "wgpu-backend", not(target_arch = "wasm32")))]
#[test]
fn wgpu_backend_resets_save_stack_and_honors_intersect_clips_and_svg_paths() {
    use op_editor_ui::{Color, Rect, RenderBackend};
    use op_host_web::wgpu_backend::WgpuWebBackend;

    let mut backend = WgpuWebBackend::new_headless(1.0, 128, 128).expect("headless wgpu");

    // Frame 1: intentionally leave an unmatched save/clip on the stack.
    backend.begin_frame();
    backend.fill_rect(
        Rect::xywh(0.0, 0.0, 128.0, 128.0),
        Color::rgb_u8(10, 12, 16),
    );
    backend.save();
    backend.clip_rect(Rect::xywh(16.0, 16.0, 48.0, 48.0));
    backend.fill_rect(
        Rect::xywh(0.0, 0.0, 128.0, 128.0),
        Color::rgb_u8(220, 40, 40),
    );
    // Deliberately omit restore() before end_frame().
    backend.end_frame();

    let frame1 = backend
        .readback_offscreen_rgba8()
        .expect("frame 1 readback");
    let px = |buf: &[u8], x: u32, y: u32| {
        let i = ((y * 128 + x) * 4) as usize;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    };
    assert!(px(&frame1, 32, 32)[0] > 200, "inside clip must be red");
    assert!(px(&frame1, 96, 96)[0] < 30, "outside clip must remain dark");

    // Frame 2: clip from Frame 1 must not leak; SVG path fits destination rect.
    backend.begin_frame();
    backend.fill_rect(
        Rect::xywh(0.0, 0.0, 128.0, 128.0),
        Color::rgb_u8(240, 240, 245),
    );
    backend.fill_svg_path_in_rect(
        "M 0 0 L 10 0 L 10 10 L 0 10 Z",
        Rect::xywh(64.0, 64.0, 48.0, 48.0),
        Color::rgb_u8(30, 160, 90),
    );
    backend.end_frame();

    let frame2 = backend
        .readback_offscreen_rgba8()
        .expect("frame 2 readback");
    assert!(
        px(&frame2, 12, 12)[0] > 220,
        "frame 2 background must not be clipped"
    );
    let svg_px = px(&frame2, 88, 88);
    assert!(
        svg_px[1] > 140 && svg_px[0] < 50,
        "SVG path must fill destination rect at (88,88), got {svg_px:?}"
    );
}

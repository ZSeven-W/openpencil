//! Resize grow/shrink verification on the headless `wgpu` desktop renderer.

#![cfg(feature = "desktop-host")]

use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_host_native::{sample_rgba8_pixel, WgpuDesktopRenderer};
use tracing_test::traced_test;

fn paint_at_size(renderer: &mut WgpuDesktopRenderer, w: u32, h: u32) -> [u8; 4] {
    renderer.resize(w, h).expect("resize wgpu renderer");
    let pixels = renderer
        .paint_to_rgba8_with_clear(Color::WHITE, |backend: &mut dyn RenderBackend| {
            backend.fill_rect(
                Rect {
                    origin: Point2D::new(10.0, 10.0),
                    size: Point2D::new((w - 20) as f32, (h - 20) as f32),
                },
                Color::RED,
            );
        })
        .expect("wgpu paint after resize");
    sample_rgba8_pixel(&pixels, w, w / 2, h / 2)
}

#[test]
fn resize_grow_then_shrink_paints_through() {
    let mut renderer =
        WgpuDesktopRenderer::new_headless(400, 300, 1.0).expect("headless wgpu renderer");

    let small_pixel = paint_at_size(&mut renderer, 400, 300);
    assert!(
        small_pixel[0] > 200 && small_pixel[1] < 60 && small_pixel[2] < 60,
        "400x300 centre expected red, got {small_pixel:?}"
    );

    let grown_pixel = paint_at_size(&mut renderer, 800, 600);
    assert!(
        grown_pixel[0] > 200 && grown_pixel[1] < 60 && grown_pixel[2] < 60,
        "800x600 centre expected red, got {grown_pixel:?}"
    );

    let shrunk_pixel = paint_at_size(&mut renderer, 400, 300);
    assert!(
        shrunk_pixel[0] > 200 && shrunk_pixel[1] < 60 && shrunk_pixel[2] < 60,
        "shrunk 400x300 centre expected red, got {shrunk_pixel:?}"
    );
}

#[traced_test]
#[test]
fn resize_emits_span_grow_and_shrink() {
    let mut renderer =
        WgpuDesktopRenderer::new_headless(400, 300, 1.0).expect("headless wgpu renderer");
    renderer.resize(800, 600).expect("resize 800x600");
    renderer.resize(400, 300).expect("resize 400x300");
    renderer.resize(0, 0).expect("resize 0x0 clamp");

    assert!(logs_contain("resize"), "resize span missing");
}

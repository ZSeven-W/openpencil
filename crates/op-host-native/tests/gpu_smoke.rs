//! Headless `wgpu` GPU smoke test: paints a red chrome rect through the live
//! `jian-gpu` + `jian-render` pipeline and reads back the RGBA8 framebuffer.

#![cfg(feature = "desktop-host")]

use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_host_native::{sample_rgba8_pixel, WgpuDesktopRenderer};

#[test]
fn gpu_smoke() {
    let mut renderer =
        WgpuDesktopRenderer::new_headless(400, 300, 1.0).expect("headless wgpu renderer init");
    let pixels = renderer
        .paint_to_rgba8_with_clear(Color::WHITE, |backend: &mut dyn RenderBackend| {
            backend.fill_rect(
                Rect {
                    origin: Point2D::new(50.0, 50.0),
                    size: Point2D::new(100.0, 100.0),
                },
                Color::RED,
            );
        })
        .expect("wgpu gpu_smoke frame");

    let red = sample_rgba8_pixel(&pixels, 400, 75, 75);
    assert!(
        red[0] > 200 && red[1] < 60 && red[2] < 60 && red[3] == 255,
        "wgpu readback expected red chrome at (75, 75), got {red:?}"
    );
    renderer.teardown().expect("wgpu teardown");
}

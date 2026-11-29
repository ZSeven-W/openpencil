//! Chrome + canvas-region composition smoke test on the headless `wgpu` surface.
//!
//! Verifies that a canvas backdrop draw followed by an overlapping chrome draw
//! in a single frame produces the expected layered pixels on both regions.

#![cfg(feature = "desktop-host")]

use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_host_native::{sample_rgba8_pixel, WgpuDesktopRenderer};

#[test]
fn gpu_chrome_stub_composition() {
    let mut renderer =
        WgpuDesktopRenderer::new_headless(800, 600, 1.0).expect("headless wgpu renderer init");

    let pixels = renderer
        .paint_to_rgba8_with_clear(Color::WHITE, |backend: &mut dyn RenderBackend| {
            // Canvas backdrop region first (blue).
            backend.fill_rect(
                Rect {
                    origin: Point2D::new(50.0, 50.0),
                    size: Point2D::new(400.0, 300.0),
                },
                Color::BLUE,
            );
            // Overlapping chrome rect second (red).
            backend.fill_rect(
                Rect {
                    origin: Point2D::new(50.0, 50.0),
                    size: Point2D::new(100.0, 100.0),
                },
                Color::RED,
            );
        })
        .expect("wgpu chrome+canvas composition frame");

    let chrome_px = sample_rgba8_pixel(&pixels, 800, 75, 75);
    assert!(
        chrome_px[0] > 200 && chrome_px[1] < 60 && chrome_px[2] < 60 && chrome_px[3] == 255,
        "chrome pixel expected red, got {chrome_px:?}"
    );

    let canvas_px = sample_rgba8_pixel(&pixels, 800, 300, 200);
    assert!(
        canvas_px[2] > 200 && canvas_px[0] < 60 && canvas_px[3] == 255,
        "canvas region expected blue, got {canvas_px:?}"
    );
    renderer.teardown().expect("wgpu teardown");
}

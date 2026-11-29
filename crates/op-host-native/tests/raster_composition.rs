//! Chrome pixel composition tests on the headless `wgpu` desktop renderer.

#![cfg(feature = "desktop-host")]

use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_host_native::{sample_rgba8_pixel, WgpuDesktopRenderer};

#[test]
fn chrome_rects_paint_at_expected_coordinates() {
    let mut renderer =
        WgpuDesktopRenderer::new_headless(500, 400, 1.0).expect("headless wgpu renderer");
    let pixels = renderer
        .paint_to_rgba8_with_clear(Color::WHITE, |backend: &mut dyn RenderBackend| {
            // Chrome rect 1: red, top-left chrome.
            backend.fill_rect(
                Rect {
                    origin: Point2D::new(50.0, 50.0),
                    size: Point2D::new(100.0, 100.0),
                },
                Color::RED,
            );
            // Chrome rect 2: black, separate region.
            backend.fill_rect(
                Rect {
                    origin: Point2D::new(250.0, 50.0),
                    size: Point2D::new(50.0, 50.0),
                },
                Color::BLACK,
            );
        })
        .expect("wgpu chrome composition frame");

    assert_eq!(
        sample_rgba8_pixel(&pixels, 500, 75, 75),
        [255, 0, 0, 255],
        "red chrome"
    );
    assert_eq!(
        sample_rgba8_pixel(&pixels, 500, 275, 75),
        [0, 0, 0, 255],
        "black chrome"
    );
    assert_eq!(
        sample_rgba8_pixel(&pixels, 500, 400, 300),
        [255, 255, 255, 255],
        "background unchanged"
    );
}

#[test]
fn translucent_rects_apply_color_alpha_once() {
    let mut renderer =
        WgpuDesktopRenderer::new_headless(32, 16, 1.0).expect("headless wgpu renderer");
    let pixels = renderer
        .paint_to_rgba8_with_clear(Color::WHITE, |backend: &mut dyn RenderBackend| {
            backend.fill_rect(
                Rect::xywh(0.0, 0.0, 8.0, 8.0),
                Color::BLACK.with_alpha(0.06),
            );
            backend.stroke_rect(
                Rect::xywh(16.0, 2.0, 8.0, 8.0),
                Color::BLACK.with_alpha(0.5),
                4.0,
            );
        })
        .expect("wgpu translucent frame");

    let hover_fill = sample_rgba8_pixel(&pixels, 32, 4, 4);
    assert!(
        (238..=242).contains(&hover_fill[0]),
        "6% black over white should remain visibly gray, got {hover_fill:?}"
    );
    assert_eq!(hover_fill[0], hover_fill[1]);
    assert_eq!(hover_fill[1], hover_fill[2]);
    assert_eq!(hover_fill[3], 255);

    let translucent_stroke = sample_rgba8_pixel(&pixels, 32, 16, 6);
    assert!(
        (125..=130).contains(&translucent_stroke[0]),
        "50% black over white should blend once, got {translucent_stroke:?}"
    );
    assert_eq!(translucent_stroke[0], translucent_stroke[1]);
    assert_eq!(translucent_stroke[1], translucent_stroke[2]);
    assert_eq!(translucent_stroke[3], 255);
}

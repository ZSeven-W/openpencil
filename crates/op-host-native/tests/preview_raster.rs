//! Pixel-level proof that Canvas Preview (Play) renders through the
//! design-canvas scene painter on `wgpu` + `JianTextMeasure`.

#![cfg(feature = "desktop-host")]

use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_host_native::{sample_rgba8_pixel, PreviewSession, WgpuDesktopRenderer};

/// `|a - b| <= tol` per channel.
fn near(actual: [u8; 4], expect: [u8; 4], tol: i32) -> bool {
    actual
        .iter()
        .zip(expect.iter())
        .all(|(a, b)| (*a as i32 - *b as i32).abs() <= tol)
}

#[test]
fn preview_paints_resolved_orange_at_the_swatch() {
    let src = r##"{
        "version": "1.1",
        "formatVersion": "1.1",
        "id": "x",
        "app": { "name": "x", "version": "1", "id": "x" },
        "variables": { "--primary": { "type": "color", "value": "#ff8800" } },
        "children": [
            {
                "type": "frame", "id": "screen", "width": 200, "height": 200,
                "children": [
                    {
                        "type": "rectangle", "id": "swatch",
                        "x": 0, "y": 0, "width": 100, "height": 100,
                        "fill": [{ "type": "solid", "color": "$--primary" }]
                    }
                ]
            }
        ]
    }"##;
    let doc = jian_ops_schema::load_str(src)
        .expect("parse var-color doc")
        .value;
    let session = PreviewSession::enter(
        &doc,
        (200.0, 200.0),
        &Default::default(),
        0,
        false,
        false,
        std::rc::Rc::new(op_pen_loader::JianTextMeasure::new()),
        0,
    )
    .expect("enter preview");

    let mut renderer =
        WgpuDesktopRenderer::new_headless(200, 200, 1.0).expect("headless wgpu renderer");
    let pixels = renderer
        .paint_to_rgba8_with_clear(Color::BLUE, |backend: &mut dyn RenderBackend| {
            session.paint_scene(
                backend,
                Rect {
                    origin: Point2D::new(0.0, 0.0),
                    size: Point2D::new(200.0, 200.0),
                },
                (0.0, 0.0),
                1.0,
                0,
            );
        })
        .expect("wgpu preview frame");

    let swatch = sample_rgba8_pixel(&pixels, 200, 25, 25);
    assert!(
        near(swatch, [0xff, 0x88, 0x00, 0xff], 4),
        "swatch should paint resolved orange #ff8800, got {swatch:?}"
    );

    let bg = sample_rgba8_pixel(&pixels, 200, 150, 150);
    assert!(
        near(bg, [0, 0, 255, 255], 4),
        "area outside the 100x100 swatch should stay background, got {bg:?}"
    );
}

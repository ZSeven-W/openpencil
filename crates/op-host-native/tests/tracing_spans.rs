//! Tracing span verification for `WgpuDesktopRenderer` lifecycle operations.

#![cfg(feature = "desktop-host")]

mod common;

use common::setup_headless_renderer;
use op_editor_ui::{Color, Rect, RenderBackend};
use tracing_test::traced_test;

#[traced_test]
#[test]
fn frame_lifecycle_spans_emitted() {
    let mut renderer = setup_headless_renderer();
    let _ = renderer
        .paint_to_rgba8(|backend: &mut dyn RenderBackend| {
            backend.fill_rect(Rect::xywh(0.0, 0.0, 32.0, 32.0), Color::RED);
        })
        .expect("paint_to_rgba8");
    renderer.resize(640, 480).expect("resize");
    renderer.set_dpi(1.5).expect("set_dpi");
    renderer.teardown().expect("teardown");

    assert!(
        logs_contain("paint_to_rgba8"),
        "paint_to_rgba8 span missing"
    );
    assert!(logs_contain("resize"), "resize span missing");
    assert!(logs_contain("set_dpi"), "set_dpi span missing");
    assert!(logs_contain("teardown"), "teardown span missing");
}

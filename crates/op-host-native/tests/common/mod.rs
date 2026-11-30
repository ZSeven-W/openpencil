//! Shared headless `wgpu` test helpers for `op-host-native`.

#![cfg(feature = "desktop-host")]
#![allow(dead_code)]

use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_host_native::WgpuDesktopRenderer;

/// Construct a default headless `WgpuDesktopRenderer` for lifecycle and tracing tests.
pub fn setup_headless_renderer() -> WgpuDesktopRenderer {
    WgpuDesktopRenderer::new_headless(400, 300, 1.0).expect("headless wgpu renderer init")
}

/// Run `iterations` real offscreen `wgpu` paint + readback cycles on an existing
/// renderer to exercise GPU buffer allocation and release for RSS stability tests.
pub fn wgpu_memory_cycle_on(renderer: &mut WgpuDesktopRenderer, iterations: usize, side: u32) {
    renderer
        .resize(side, side)
        .expect("wgpu memory cycle resize");
    let rect = Rect {
        origin: Point2D::new(10.0, 10.0),
        size: Point2D::new(
            (side.saturating_sub(20)) as f32,
            (side.saturating_sub(20)) as f32,
        ),
    };
    for _ in 0..iterations {
        let pixels = renderer
            .paint_to_rgba8_with_clear(Color::WHITE, |backend: &mut dyn RenderBackend| {
                backend.fill_rect(rect, Color::RED);
            })
            .expect("wgpu memory cycle frame");
        std::hint::black_box(pixels);
    }
}

/// Run `iterations` real offscreen `wgpu` paint + readback cycles on a fresh
/// renderer, then tear it down.
pub fn wgpu_memory_cycle(iterations: usize, side: u32) {
    let mut renderer =
        WgpuDesktopRenderer::new_headless(side, side, 1.0).expect("headless wgpu renderer init");
    wgpu_memory_cycle_on(&mut renderer, iterations, side);
    renderer.teardown().expect("wgpu memory cycle teardown");
}

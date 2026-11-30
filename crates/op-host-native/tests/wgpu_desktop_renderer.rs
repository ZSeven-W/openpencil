//! Headless `wgpu` integration tests for `op-host-native` (`wgpu-backend`).
//!
//! Exercises the real `jian-gpu` + `jian-render::PainterSceneAdapter` +
//! `jian-text` + `jian-a11y` pipeline without requiring a desktop window:
//! - Direct `RenderBackend` (`jian_widgets::Painter`) rendering + pixel readback
//! - Resize and HiDPI (`2.0x`) reconfiguration
//! - `DeviceLost` epoch bump + transparent recovery
//! - Full live `WidgetHostNative` editor UI rendering under dual-run (`gl-host,wgpu-backend`)

#![cfg(feature = "wgpu-backend")]

use std::sync::Mutex;

use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_host_native::{sample_rgba8_pixel, RendererKind, RendererSelection, WgpuDesktopRenderer};

static WGPU_RENDERER_TEST_LOCK: Mutex<()> = Mutex::new(());

fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color { r, g, b, a }
}

#[test]
fn headless_wgpu_renders_painter_shapes_resize_dpi_and_recovers_device_lost() {
    let _wgpu = WGPU_RENDERER_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut renderer =
        WgpuDesktopRenderer::new_headless(240, 160, 1.0).expect("headless wgpu renderer init");
    assert_eq!(renderer.physical_size(), (240, 160));
    assert_eq!(renderer.device_epoch(), 1);
    assert_eq!(renderer.recovery_count(), 0);
    assert!(!renderer.adapter_name().is_empty());

    // 1. Paint a colored rounded rect + gradient + stroke at 1x DPI.
    let frame_1x = renderer
        .paint_to_rgba8(|backend: &mut dyn RenderBackend| {
            backend.fill_rect(
                Rect::xywh(0.0, 0.0, 240.0, 160.0),
                rgba(0.10, 0.12, 0.16, 1.0),
            );
            backend.fill_round_rect(
                Rect::xywh(24.0, 24.0, 96.0, 64.0),
                8.0,
                rgba(0.90, 0.25, 0.20, 1.0),
            );
            backend.fill_round_rect_linear_gradient(
                Rect::xywh(136.0, 24.0, 80.0, 64.0),
                6.0,
                &[
                    (0.0, rgba(0.15, 0.45, 0.95, 1.0)),
                    (1.0, rgba(0.15, 0.85, 0.55, 1.0)),
                ],
                90.0,
                1.0,
            );
            backend.stroke_line(
                Point2D::new(24.0, 120.0),
                Point2D::new(216.0, 120.0),
                rgba(1.0, 1.0, 1.0, 1.0),
                2.0,
            );
        })
        .expect("1x wgpu frame");
    assert_eq!(frame_1x.len(), 240 * 160 * 4);

    let bg = sample_rgba8_pixel(&frame_1x, 240, 8, 8);
    assert!(
        bg[3] == 255 && bg[0] < 40 && bg[2] > 25,
        "unexpected bg={bg:?}"
    );

    let red = sample_rgba8_pixel(&frame_1x, 240, 72, 56);
    assert!(
        red[0] > 210 && red[1] < 80 && red[2] < 70 && red[3] == 255,
        "unexpected red rect pixel={red:?}"
    );

    // 2. Resize + HiDPI 2.0x scaling must double the physical buffer and shift
    //    logical coordinates proportionally.
    renderer.resize(160, 120).expect("resize");
    renderer.set_dpi(2.0).expect("set dpi 2x");
    assert_eq!(renderer.physical_size(), (320, 240));
    assert!((renderer.dpi() - 2.0).abs() < 1e-5);

    let rgba_2x = renderer
        .paint_to_rgba8(|backend: &mut dyn RenderBackend| {
            backend.fill_rect(
                Rect::xywh(0.0, 0.0, 160.0, 120.0),
                rgba(0.05, 0.05, 0.08, 1.0),
            );
            backend.fill_rect(
                Rect::xywh(80.0, 60.0, 60.0, 40.0),
                rgba(0.20, 0.85, 0.35, 1.0),
            );
        })
        .expect("2x wgpu frame");
    assert_eq!(rgba_2x.len(), 320 * 240 * 4);
    // Logical (100, 80) maps to physical (200, 160) at 2x DPI.
    let green_2x = sample_rgba8_pixel(&rgba_2x, 320, 200, 160);
    assert!(
        green_2x[1] > 200 && green_2x[0] < 70 && green_2x[3] == 255,
        "unexpected 2x green pixel={green_2x:?}"
    );

    // 3. Simulate DeviceLost and verify epoch bump + clean frame recovery.
    renderer.simulate_device_lost("integration test driver reset");
    let rgba_recovered = renderer
        .paint_to_rgba8(|backend: &mut dyn RenderBackend| {
            backend.fill_rect(
                Rect::xywh(0.0, 0.0, 160.0, 120.0),
                rgba(0.20, 0.40, 0.90, 1.0),
            );
        })
        .expect("frame after device-lost recovery");
    assert_eq!(renderer.device_epoch(), 2);
    assert_eq!(renderer.recovery_count(), 1);
    let blue = sample_rgba8_pixel(&rgba_recovered, 320, 160, 120);
    assert!(
        blue[2] > 210 && blue[0] < 70 && blue[3] == 255,
        "unexpected post-recovery blue pixel={blue:?}"
    );

    // 4. Verify RendererSelection resolves `wgpu`.
    let sel = RendererSelection::resolve_from_str(Some("wgpu"));
    assert_eq!(sel.active, RendererKind::Wgpu);
    assert!(sel.fallback_reason.is_none());
    let _ = renderer.teardown();
}

#[cfg(feature = "widget-host")]
#[test]
fn headless_wgpu_renders_live_widget_host_editor_frame() {
    let _wgpu = WGPU_RENDERER_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut host = op_host_native::WidgetHostNative::new();
    let mut renderer =
        WgpuDesktopRenderer::new_headless(640, 400, 1.0).expect("headless wgpu renderer init");

    let rgba = renderer
        .paint_host_to_rgba8(&mut host)
        .expect("live WidgetHostNative wgpu frame");
    assert_eq!(rgba.len(), 640 * 400 * 4);

    // Verify the rendered editor chrome + canvas is non-empty and multi-toned
    // (not a solid black/unpainted surface).
    let mut distinct_rgb = std::collections::HashSet::new();
    for chunk in rgba.chunks_exact(4).step_by(17) {
        distinct_rgb.insert((chunk[0], chunk[1], chunk[2]));
        if distinct_rgb.len() >= 12 {
            break;
        }
    }
    assert!(
        distinct_rgb.len() >= 8,
        "expected rich multi-tone editor UI frame on wgpu, got only {} distinct sampled colors",
        distinct_rgb.len()
    );

    // Verify jian-a11y DesktopBridge accepts the host's live AccessKit update.
    let update = host.accessibility_tree_update(640.0, 400.0);
    assert!(!update.nodes.is_empty());
    renderer
        .a11y_bridge_mut()
        .publish_update(update, std::collections::HashMap::new());
    assert!(renderer.a11y_bridge_mut().request_initial_tree().is_some());
    let _ = renderer.teardown();
}

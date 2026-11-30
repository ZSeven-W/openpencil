//! Headless `wgpu` integration smoke tests verifying `EditorShellMode::KitPrimary`
//! on `op-host-web`: full main-frame `EditorKitShell` rendering via `WgpuWebBackend`,
//! live pointer/keyboard/wheel routing into `EditorState`, dark/light theme luma
//! verification, multi-surface rendering, and `SpatialAriaState` DOM-mirror diffing.

#![cfg(all(feature = "web", feature = "wgpu-backend", not(target_arch = "wasm32")))]

use std::collections::HashSet;

use op_editor_core::{ThemeMode, Tool};
use op_editor_ui::kit_panels::{EditorShellMode, ElementId, KitModifiers, KitShellSurface};
use op_editor_ui::{Point2D, Rect, RenderBackend};
use op_host_web::a11y_dom::SpatialAriaState;
use op_host_web::wgpu_backend::WgpuWebBackend;
use op_host_web::WidgetHost;

const WEB_W: u32 = 1280;
const WEB_H: u32 = 760;

fn render_web_frame(host: &mut WidgetHost, backend: &mut WgpuWebBackend) -> Vec<u8> {
    backend.begin_frame();
    host.paint_dyn(backend, WEB_W as f32, WEB_H as f32);
    backend.end_frame();
    assert!(
        backend.last_error().is_none(),
        "unexpected WgpuWebBackend error: {:?}",
        backend.last_error()
    );
    backend
        .readback_offscreen_rgba8()
        .expect("readback web headless wgpu RGBA8")
}

fn inspect_frame_pixels(bytes: &[u8]) -> (usize, f64) {
    assert_eq!(bytes.len(), (WEB_W * WEB_H * 4) as usize);
    let mut distinct_rgb = HashSet::new();
    let mut sum_luma = 0.0f64;
    for chunk in bytes.chunks_exact(4) {
        assert!(chunk[3] > 0, "expected opaque composited web pixel");
        distinct_rgb.insert((chunk[0] >> 3, chunk[1] >> 3, chunk[2] >> 3));
        sum_luma += 0.2126 * f64::from(chunk[0])
            + 0.7152 * f64::from(chunk[1])
            + 0.0722 * f64::from(chunk[2]);
    }
    (distinct_rgb.len(), sum_luma / f64::from(WEB_W * WEB_H))
}

#[test]
fn web_kit_primary_renders_full_wgpu_frame_routes_input_and_feeds_spatial_aria() {
    let mut host = WidgetHost::new();
    assert_eq!(host.shell_mode(), EditorShellMode::ClassicFallback);
    host.set_shell_mode(EditorShellMode::KitPrimary);
    assert_eq!(host.shell_mode(), EditorShellMode::KitPrimary);
    host.set_shell_mode(EditorShellMode::ClassicFallback);
    assert_eq!(host.shell_mode(), EditorShellMode::ClassicFallback);
    host.set_shell_mode(EditorShellMode::KitPrimary);
    assert_eq!(host.shell_mode(), EditorShellMode::KitPrimary);

    let mut backend = WgpuWebBackend::new_headless(1.0, WEB_W, WEB_H)
        .expect("initialize headless WgpuWebBackend");

    // 1. Render Dark KitPrimary frame through `WidgetHost::paint_dyn`.
    host.editor_state_mut().editor_ui.theme_mode = ThemeMode::Dark;
    let dark_bytes = render_web_frame(&mut host, &mut backend);
    let (dark_buckets, dark_luma) = inspect_frame_pixels(&dark_bytes);
    assert!(
        dark_buckets >= 6,
        "expected rich multi-color web KitPrimary frame, got {dark_buckets} buckets"
    );

    // 2. Render Light KitPrimary frame and confirm GPU luma shift.
    host.editor_state_mut().editor_ui.theme_mode = ThemeMode::Light;
    let light_bytes = render_web_frame(&mut host, &mut backend);
    let (light_buckets, light_luma) = inspect_frame_pixels(&light_bytes);
    assert!(light_buckets >= 6);
    assert!(
        light_luma - dark_luma > 25.0,
        "expected Light web KitPrimary luma ({light_luma:.1}) > Dark ({dark_luma:.1}) by > 25"
    );

    // 3. Switch surfaces and render each via real headless wgpu.
    for surface in [
        KitShellSurface::DesignCanvas,
        KitShellSurface::TokensExportAi,
        KitShellSurface::DevMotionSlides,
        KitShellSurface::StudioAndAssets,
    ] {
        host.set_web_kit_shell_surface(surface)
            .expect("switch web KitShellSurface");
        let frame = render_web_frame(&mut host, &mut backend);
        let (buckets, _) = inspect_frame_pixels(&frame);
        assert!(buckets >= 4, "web surface {surface:?} rendered blank");
    }
    host.set_web_kit_shell_surface(KitShellSurface::DesignCanvas)
        .expect("restore web workbench");

    // 4. Main `apply_press` + `apply_release_with_viewport` routes click into EditorState.
    let viewport = Rect::xywh(0.0, 0.0, WEB_W as f32, WEB_H as f32);
    let layout = host
        .layout_web_kit_shell(viewport, 1.0)
        .expect("layout web KitPrimary");
    let text_btn = layout
        .element_bounds
        .get(&ElementId::from("op-kit-tool-text"))
        .copied()
        .expect("Text tool button laid out in web KitPrimary toolbar");
    let tap_x = text_btn.origin.x + text_btn.size.x * 0.5;
    let tap_y = text_btn.origin.y + text_btn.size.y * 0.5;

    assert_eq!(host.editor_state().tool, Tool::Select);
    let _ = host.apply_press(tap_x, tap_y, WEB_W as f32, WEB_H as f32);
    assert!(host.apply_release_with_viewport(WEB_W as f32, WEB_H as f32));
    assert_eq!(host.editor_state().tool, Tool::Text);

    // 5. Live keyboard + Ctrl+wheel zoom mutate web EditorState.
    assert!(host
        .route_web_kit_key("f", KitModifiers::empty(), false)
        .expect("web key f"));
    assert_eq!(host.editor_state().tool, Tool::Frame);

    let zoom_before = host.editor_state().viewport.zoom;
    assert!(host
        .route_web_kit_wheel(Point2D::new(640.0, 400.0), 0.0, 40.0, KitModifiers::CONTROL)
        .expect("web wheel zoom"));
    assert!(host.editor_state().viewport.zoom > zoom_before);

    // 6. Main `accessibility_tree_update` emits EditorKitShell tree -> SpatialAriaState DOM patches.
    let tree = host.accessibility_tree_update(WEB_W as f32, WEB_H as f32);
    assert!(tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == accesskit::Role::Toolbar));
    let mut aria = SpatialAriaState::new();
    let patches = aria.diff(&tree, 1.0, 1.0);
    assert!(!patches.is_empty());
    assert!(!aria.is_empty());
    assert!(backend.frames_presented() >= 6);
}

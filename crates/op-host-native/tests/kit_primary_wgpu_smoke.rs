//! Headless `wgpu` integration smoke tests verifying `EditorShellMode::KitPrimary`
//! on `op-host-native`: full main-frame `EditorKitShell` rendering to RGBA8 pixels,
//! live pointer/keyboard/wheel routing into `EditorState`, dark/light theme delta,
//! multi-surface switching, and live AccessKit `TreeUpdate` emission.

#![cfg(feature = "widget-host")]

use std::collections::HashSet;

use op_editor_core::{ThemeMode, Tool};
use op_editor_ui::kit_panels::{EditorShellMode, ElementId, KitModifiers, KitShellSurface};
use op_editor_ui::{Color, Point2D, Rect};
use op_host_native::wgpu_renderer::WgpuDesktopRenderer;
use op_host_native::widget_host::WidgetHostNative;

const VIEWPORT_W: u32 = 1280;
const VIEWPORT_H: u32 = 760;

fn summarize_rgba8(rgba: &[u8]) -> (usize, usize, f64) {
    assert_eq!(rgba.len(), (VIEWPORT_W * VIEWPORT_H * 4) as usize);
    let mut non_zero_alpha = 0usize;
    let mut palette: HashSet<(u8, u8, u8)> = HashSet::new();
    let mut luma_sum = 0.0f64;
    for px in rgba.chunks_exact(4) {
        if px[3] > 0 {
            non_zero_alpha += 1;
        }
        palette.insert((px[0] & 0xF8, px[1] & 0xF8, px[2] & 0xF8));
        luma_sum +=
            0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2]);
    }
    let mean_luma = luma_sum / f64::from(VIEWPORT_W * VIEWPORT_H);
    (non_zero_alpha, palette.len(), mean_luma)
}

#[test]
fn native_kit_primary_renders_full_wgpu_frame_routes_input_and_emits_a11y() {
    let mut host = WidgetHostNative::new();
    assert_eq!(host.shell_mode(), EditorShellMode::ClassicFallback);

    host.set_shell_mode(EditorShellMode::KitPrimary);
    assert_eq!(host.shell_mode(), EditorShellMode::KitPrimary);

    host.set_shell_mode(EditorShellMode::ClassicFallback);
    assert_eq!(host.shell_mode(), EditorShellMode::ClassicFallback);

    host.set_shell_mode(EditorShellMode::KitPrimary);
    assert_eq!(host.shell_mode(), EditorShellMode::KitPrimary);

    let mut gpu = WgpuDesktopRenderer::new_headless(VIEWPORT_W, VIEWPORT_H, 1.0)
        .expect("headless native wgpu renderer");

    // 1. Render full KitPrimary frame in Dark mode via main host `paint()`.
    host.editor_state_mut().editor_ui.theme_mode = ThemeMode::Dark;
    let dark_rgba = gpu
        .paint_to_rgba8_with_clear(Color::rgb_u8(16, 16, 20), |backend| {
            host.paint(backend, VIEWPORT_W as f32, VIEWPORT_H as f32);
        })
        .expect("render native KitPrimary dark frame");
    let (dark_alpha, dark_colors, dark_luma) = summarize_rgba8(&dark_rgba);
    assert_eq!(dark_alpha, (VIEWPORT_W * VIEWPORT_H) as usize);
    assert!(
        dark_colors >= 6,
        "expected rich multi-color KitPrimary chrome, got {dark_colors} buckets"
    );

    // 2. Switch to Light mode and verify real GPU luma delta.
    host.editor_state_mut().editor_ui.theme_mode = ThemeMode::Light;
    let light_rgba = gpu
        .paint_to_rgba8_with_clear(Color::rgb_u8(245, 245, 248), |backend| {
            host.paint(backend, VIEWPORT_W as f32, VIEWPORT_H as f32);
        })
        .expect("render native KitPrimary light frame");
    let (_, light_colors, light_luma) = summarize_rgba8(&light_rgba);
    assert!(light_colors >= 6);
    assert!(
        light_luma - dark_luma > 25.0,
        "expected Light KitPrimary luma ({light_luma:.1}) > Dark ({dark_luma:.1}) by > 25"
    );

    // 3. Render every KitShellSurface through the live native host `paint()` path.
    for surface in [
        KitShellSurface::DesignCanvas,
        KitShellSurface::TokensExportAi,
        KitShellSurface::DevMotionSlides,
        KitShellSurface::StudioAndAssets,
    ] {
        host.set_kit_shell_surface(surface)
            .expect("switch native KitShellSurface");
        let pixels = gpu
            .paint_to_rgba8_with_clear(Color::rgb_u8(20, 20, 24), |backend| {
                host.paint(backend, VIEWPORT_W as f32, VIEWPORT_H as f32);
            })
            .expect("render native surface frame");
        let (_, buckets, _) = summarize_rgba8(&pixels);
        assert!(buckets >= 4, "surface {surface:?} rendered blank");
    }
    host.set_kit_shell_surface(KitShellSurface::DesignCanvas)
        .expect("restore workbench surface");

    // 4. Route live pointer press+release through main host `apply_press` / `apply_release_with_viewport`.
    let viewport = Rect::xywh(0.0, 0.0, VIEWPORT_W as f32, VIEWPORT_H as f32);
    let layout = host
        .layout_kit_shell(viewport, 1.0)
        .expect("layout native KitPrimary");
    let frame_btn = layout
        .element_bounds
        .get(&ElementId::from("op-kit-tool-frame"))
        .copied()
        .expect("Frame button laid out in KitPrimary toolbar");
    let cx = frame_btn.origin.x + frame_btn.size.x * 0.5;
    let cy = frame_btn.origin.y + frame_btn.size.y * 0.5;

    assert_eq!(host.editor_state().tool, Tool::Select);
    let _ = host.apply_press(cx, cy, VIEWPORT_W as f32, VIEWPORT_H as f32);
    assert!(host.apply_release_with_viewport(VIEWPORT_W as f32, VIEWPORT_H as f32));
    assert_eq!(host.editor_state().tool, Tool::Frame);

    // 5. Keyboard shortcut + scroll wheel mutate live EditorState.
    assert!(host
        .dispatch_kit_shell_key_down("t", KitModifiers::empty(), false)
        .expect("key t"));
    assert_eq!(host.editor_state().tool, Tool::Text);

    let pan_before = host.editor_state().viewport.pan_y;
    assert!(host
        .dispatch_kit_shell_scroll_wheel(
            Point2D::new(640.0, 400.0),
            0.0,
            28.0,
            KitModifiers::empty(),
        )
        .expect("wheel pan"));
    assert!((host.editor_state().viewport.pan_y - (pan_before + 28.0)).abs() < 0.01);

    // 6. Main host `accessibility_tree_update` returns live EditorKitShell AccessKit tree.
    let tree = host.accessibility_tree_update(VIEWPORT_W as f32, VIEWPORT_H as f32);
    assert!(tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == accesskit::Role::Toolbar));
    assert!(tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == accesskit::Role::Button));
}

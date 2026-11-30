//! End-to-end pure-Rust GPU/runtime smoke suite for `openpencil-desktop`.
//!
//! Verifies the full desktop vertical stack with ZERO Skia and ZERO OpenGL:
//! 1. `JianTextMeasure` (`op_pen_loader` + `jian_text::JianMeasure` + bundled
//!    design fonts) installs cleanly as the active layout measurement backend and
//!    shapes/measures Latin + CJK + multiline text runs.
//! 2. `WgpuDesktopRenderer` renders a live `WidgetHostNative` editor frame via
//!    headless `4x MSAA` `wgpu` to crisp non-blank RGBA8 pixels, supports HiDPI
//!    `resize()` + `set_dpi()`, and automatically recovers from `DeviceLost`
//!    (bumping `device_epoch` and `recovery_count`).
//! 3. `DesktopBridge` (`jian-a11y`) + `WidgetHostNative::accessibility_tree_update`
//!    exposes the platform AccessKit backend and publishes a valid, non-empty
//!    accessibility tree including Layer-3 canvas nodes.
//! 4. `EditorKitHostMount` (`op_editor_ui::kit_panels`) paints into the real
//!    `WgpuDesktopRenderer` backend, emits AccessKit `TreeUpdate`s, and routes
//!    live keyboard/action/surface events straight into `EditorState`.
//! 5. `op-render-export` (via `op_host_services::export`) runs a complete
//!    headless `wgpu` PNG, WebP (`zenwebp`), and pure-Rust `krilla` vector PDF
//!    round-trip from a canonical `.op` `EditorState`.

#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use std::collections::HashMap;
use std::sync::Mutex;

static DESKTOP_WGPU_LOCK: Mutex<()> = Mutex::new(());

use accesskit::{Action, ActionRequest, Role};
use jian_a11y::DesktopBridge;
use jian_core::layout::measure::{FontStyleKind, MeasureBackend, MeasureRequest, StyledRun};
use op_editor_core::{EditorState, Tool};
use op_editor_ui::accessibility::node_id;
use op_editor_ui::accessibility_regions::CANVAS_WIDGET_ID;
use op_editor_ui::kit_panels::{
    EditorKitHostMount, KitModifiers, KitShellCommandAction, KitShellIntent, KitShellSurface,
};
use op_editor_ui::widgets::{WidgetId, ROOT_WIDGET_ID};
use op_editor_ui::{Color, Rect};
use op_host_native::{bundled_design_fonts, WgpuDesktopRenderer, WidgetHostNative};
use op_host_services::export::{
    render_page_raster_bytes_wgpu, render_page_webp_bytes_wgpu, render_scene_pdf_bytes_with_wgpu,
    KrillaPdfOptions, RasterFormat, WebpMode, WgpuSceneRasterizer,
};
use op_pen_loader::{
    active_measure_backend_kind, editor_state_to_active_page_export_layout_scene,
    use_jian_text_measure_backend, JianTextMeasure, MeasureBackendKind,
};

fn non_black_pixel_count(rgba8: &[u8]) -> usize {
    rgba8
        .chunks_exact(4)
        .filter(|px| px[3] > 0 && (px[0] > 16 || px[1] > 16 || px[2] > 16))
        .count()
}

fn non_uniform_color_channels(rgba8: &[u8]) -> bool {
    let mut first: Option<[u8; 3]> = None;
    for px in rgba8.chunks_exact(4) {
        if px[3] == 0 {
            continue;
        }
        let rgb = [px[0], px[1], px[2]];
        if let Some(base) = first {
            if rgb != base {
                return true;
            }
        } else {
            first = Some(rgb);
        }
    }
    false
}

#[test]
fn desktop_bundled_fonts_and_jian_text_measure_vertical_stack() {
    bundled_design_fonts::register();
    assert!(
        jian_text::font_generation() >= 1,
        "bundled design fonts must bump jian-text font_generation"
    );
    assert!(
        !jian_text::list_bundled_families()
            .expect("list bundled design font families")
            .is_empty(),
        "bundled design font families must be registered in jian-text"
    );

    use_jian_text_measure_backend();
    assert_eq!(
        active_measure_backend_kind(),
        MeasureBackendKind::JianText,
        "op-pen-loader must actively use pure-Rust JianTextMeasure"
    );

    let measure = JianTextMeasure::new();
    let single_run = [StyledRun {
        text: "OpenPencil Pure-Rust WGPU",
        font_family: Some("Inter"),
        font_size: 16.0,
        font_weight: 400,
        font_style: FontStyleKind::Normal,
        letter_spacing: 0.0,
    }];
    let single = measure.measure(&MeasureRequest {
        runs: &single_run,
        line_height: 0.0,
        max_width: None,
    });
    assert!(
        single.width > 80.0 && single.height > 12.0,
        "expected positive metrics for single-line Latin run, got {single:?}"
    );
    assert_eq!(single.line_count, 1);

    let wrapped_run = [StyledRun {
        text: "OpenPencil desktop typography shaping and multiline wrapping verification",
        font_family: Some("Inter"),
        font_size: 16.0,
        font_weight: 600,
        font_style: FontStyleKind::Normal,
        letter_spacing: 0.0,
    }];
    let wrapped = measure.measure(&MeasureRequest {
        runs: &wrapped_run,
        line_height: 1.3,
        max_width: Some(140.0),
    });
    assert!(
        wrapped.line_count >= 2 && wrapped.height > single.height,
        "wrapped paragraph should break across multiple lines, got {wrapped:?}"
    );
}

#[test]
fn desktop_wgpu_renderer_widget_host_a11y_and_device_lost_recovery() {
    let _wgpu = DESKTOP_WGPU_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    bundled_design_fonts::register();
    use_jian_text_measure_backend();

    let (logical_w, logical_h) = (1280u32, 800u32);
    let mut renderer = WgpuDesktopRenderer::new_headless(logical_w, logical_h, 1.0)
        .expect("initialize headless 4x MSAA WgpuDesktopRenderer");
    assert_eq!(renderer.physical_size(), (logical_w, logical_h));
    assert_eq!(renderer.device_epoch(), 1);
    assert_eq!(renderer.recovery_count(), 0);
    assert!(
        !renderer.adapter_name().is_empty(),
        "wgpu adapter name must be populated"
    );

    let mut host = WidgetHostNative::new();
    *host.editor_state_mut() = EditorState::sample();
    host.mark_editor_state_dirty();

    // Paint live WidgetHostNative editor frame via headless 4x MSAA wgpu.
    let frame_1x = renderer
        .paint_host_to_rgba8(&mut host)
        .expect("paint live WidgetHostNative frame on wgpu");
    assert_eq!(frame_1x.len(), (logical_w * logical_h * 4) as usize);
    let lit_1x = non_black_pixel_count(&frame_1x);
    assert!(
        lit_1x > 25_000 && non_uniform_color_channels(&frame_1x),
        "live desktop editor frame must render crisp multi-tone UI ({lit_1x} lit px)"
    );

    // Verify DesktopBridge compiled backend + AccessKit TreeUpdate publishing.
    let backend_name = DesktopBridge::compiled_backend_name();
    assert!(
        matches!(
            backend_name,
            "accesskit_macos" | "accesskit_windows" | "accesskit_unix"
        ),
        "unexpected desktop AccessKit backend: {backend_name}"
    );

    let update = host.accessibility_tree_update(logical_w as f32, logical_h as f32);
    let tree = update
        .tree
        .as_ref()
        .expect("WidgetHostNative AccessKit TreeUpdate must carry root Tree");
    assert_eq!(tree.root, node_id(ROOT_WIDGET_ID));
    let canvas_node_id = node_id(WidgetId::new(CANVAS_WIDGET_ID));
    let (_, canvas_node) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == canvas_node_id)
        .expect("CanvasViewport region must appear in AccessKit tree");
    assert!(
        !canvas_node.children().is_empty(),
        "EditorState::sample() must project Layer-3 canvas SceneNodes under CanvasViewport"
    );

    let mut id_map = HashMap::new();
    id_map.insert(canvas_node_id, "canvas-viewport".to_owned());
    renderer
        .a11y_bridge_mut()
        .publish_update(update.clone(), id_map);
    let initial_tree = renderer
        .a11y_bridge_mut()
        .request_initial_tree()
        .expect("DesktopBridge must return published initial TreeUpdate");
    assert_eq!(initial_tree.nodes.len(), update.nodes.len());
    renderer
        .a11y_bridge_mut()
        .enqueue_action(&ActionRequest {
            action: Action::Focus,
            target_tree: accesskit::TreeId::ROOT,
            target_node: canvas_node_id,
            data: None,
        })
        .expect("enqueue AccessKit Focus action on CanvasViewport");
    assert_eq!(renderer.a11y_bridge_mut().drain_intents().len(), 1);

    // Resize + HiDPI @2x render.
    renderer
        .resize(640, 400)
        .expect("resize WgpuDesktopRenderer to 640x400");
    renderer
        .set_dpi(2.0)
        .expect("set WgpuDesktopRenderer DPI to 2.0");
    assert_eq!(renderer.physical_size(), (1280, 800));
    let frame_2x = renderer
        .paint_host_to_rgba8(&mut host)
        .expect("paint HiDPI @2x WidgetHostNative frame");
    assert_eq!(frame_2x.len(), (1280 * 800 * 4) as usize);
    assert!(non_black_pixel_count(&frame_2x) > 25_000);

    // Simulated DeviceLost recovery on next live frame.
    renderer.simulate_device_lost("wave9 openpencil-desktop simulated GPU reset");
    let frame_recovered = renderer
        .paint_host_to_rgba8(&mut host)
        .expect("auto-recover WgpuDesktopRenderer after DeviceLost");
    assert_eq!(renderer.device_epoch(), 2);
    assert_eq!(renderer.recovery_count(), 1);
    assert_eq!(frame_recovered.len(), (1280 * 800 * 4) as usize);
    let lit_recovered = non_black_pixel_count(&frame_recovered);
    assert!(
        lit_recovered > 25_000 && non_uniform_color_channels(&frame_recovered),
        "post-DeviceLost editor frame must remain crisp ({lit_recovered} lit px)"
    );
    let _ = renderer.teardown();
}

#[test]
fn desktop_editor_kit_host_mount_renders_on_wgpu_and_routes_live_intents() {
    let _wgpu = DESKTOP_WGPU_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    bundled_design_fonts::register();

    let mut state = EditorState::sample();
    let mut mount =
        EditorKitHostMount::from_editor(&state).expect("mount EditorKitHostMount from EditorState");

    let (w, h) = (1280u32, 760u32);
    let mut renderer =
        WgpuDesktopRenderer::new_headless(w, h, 1.0).expect("headless WgpuDesktopRenderer");
    let bounds = Rect::xywh(0.0, 0.0, w as f32, h as f32);

    let mut bridge_out = None;
    let rgba8 = renderer
        .paint_to_rgba8_with_clear(Color::rgb_u8(16, 18, 22), |backend| {
            let out = mount
                .paint_into(backend, bounds)
                .expect("paint EditorKitHostMount into wgpu PainterSceneAdapter");
            bridge_out = Some(out);
        })
        .expect("render EditorKitHostMount frame on wgpu");
    let bridge_out = bridge_out.expect("EditorKitHostMount paint bridge output");

    assert_eq!(rgba8.len(), (w * h * 4) as usize);
    assert!(
        non_black_pixel_count(&rgba8) > 20_000 && non_uniform_color_channels(&rgba8),
        "EditorKitHostMount must paint non-blank jian-kit shell UI via wgpu"
    );
    assert!(
        !bridge_out.a11y_tree.nodes.is_empty(),
        "EditorKitHostMount must emit AccessKit nodes"
    );
    assert!(
        bridge_out
            .a11y_tree
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::Button || node.role() == Role::Tab),
        "EditorKitHostMount AccessKit tree must expose interactive roles"
    );

    // Route typed actions + keyboard events through EditorKitHostMount into EditorState.
    let set_frame = KitShellCommandAction(KitShellIntent::SetTool(Tool::Frame));
    assert!(mount.dispatch_action(&set_frame, &mut state));
    assert_eq!(state.tool, Tool::Frame);

    let open_palette = KitShellCommandAction(KitShellIntent::SetCommandPaletteOpen(true));
    assert!(mount.dispatch_action(&open_palette, &mut state));
    assert!(mount.command_palette_open());

    let switch_surface = KitShellCommandAction(KitShellIntent::SwitchSurface(
        KitShellSurface::StudioAndAssets,
    ));
    assert!(mount.dispatch_action(&switch_surface, &mut state));
    assert_eq!(mount.active_surface(), KitShellSurface::StudioAndAssets);

    // Dispatch a key event and verify AccessKit tree stays coherent after mutations.
    let _ = mount.dispatch_key_down("Escape", KitModifiers::empty(), false, &mut state);
    let updated_a11y = mount.accessibility_tree_update();
    assert!(updated_a11y.tree.is_some());
    assert!(!updated_a11y.nodes.is_empty());
    let _ = renderer.teardown();
}

#[test]
fn desktop_wgpu_export_roundtrip_png_webp_and_krilla_vector_pdf() {
    let _wgpu = DESKTOP_WGPU_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    bundled_design_fonts::register();
    use_jian_text_measure_backend();

    let state = EditorState::sample();
    let scene = editor_state_to_active_page_export_layout_scene(&state);
    let page = scene
        .pages
        .first()
        .expect("EditorState::sample() export LayoutScene must have an active page");

    let mut rasterizer =
        WgpuSceneRasterizer::new_headless().expect("initialize headless WgpuSceneRasterizer");

    // 1. Pure-Rust wgpu PNG export + decode verification.
    let png_bytes = render_page_raster_bytes_wgpu(&mut rasterizer, page, RasterFormat::Png, 1.0)
        .expect("export PNG via headless wgpu");
    assert!(
        png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "PNG output must start with valid PNG signature"
    );
    let decoded_png = image::load_from_memory(&png_bytes)
        .expect("decode exported PNG with image crate")
        .to_rgba8();
    assert!(decoded_png.width() > 0 && decoded_png.height() > 0);
    assert!(
        non_black_pixel_count(decoded_png.as_raw()) > 1_000,
        "exported PNG must contain rendered design content"
    );

    // 2. Pure-Rust wgpu WebP (`zenwebp`) export + decode verification.
    let webp_bytes = render_page_webp_bytes_wgpu(&mut rasterizer, page, WebpMode::Lossless, 1.0)
        .expect("export WebP via headless wgpu + zenwebp");
    assert!(
        webp_bytes.len() > 16 && &webp_bytes[0..4] == b"RIFF" && &webp_bytes[8..12] == b"WEBP",
        "WebP output must have RIFF....WEBP header"
    );
    let decoded_webp = image::load_from_memory(&webp_bytes)
        .expect("decode exported WebP with image crate")
        .to_rgba8();
    assert_eq!(decoded_webp.dimensions(), decoded_png.dimensions());
    assert!(non_black_pixel_count(decoded_webp.as_raw()) > 1_000);

    // 3. Pure-Rust `krilla` vector PDF with `@2x` wgpu local raster fallback.
    let mut pdf_opts = KrillaPdfOptions::default();
    let pdf_bytes = render_scene_pdf_bytes_with_wgpu(&mut rasterizer, &scene, &mut pdf_opts)
        .expect("export krilla vector PDF with wgpu local rasterizer");
    assert!(
        pdf_bytes.starts_with(b"%PDF-"),
        "PDF output must begin with %PDF- header"
    );
    assert!(
        pdf_bytes.windows(5).any(|w| w == b"%%EOF"),
        "PDF output must contain %%EOF trailer"
    );
    assert!(
        pdf_bytes.len() > 1_024,
        "PDF output unexpectedly small ({} bytes)",
        pdf_bytes.len()
    );
}

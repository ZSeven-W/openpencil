//! Wave 7 integration tests for the unified [`EditorKitShell`] and
//! [`EditorKitHostMount`], proving ALL 14 OpenPencil UI families render cleanly
//! through `jian-kit` + `jian-ui` with AccessKit semantics and native headless
//! `wgpu` pixel verification.

use jian_kit::ToastKind;
use jian_ui::accesskit::Role;
use jian_ui::{Color, Rect, TestAppContext};
use op_editor_core::{EditorState, ThemeMode};
use op_editor_ui::kit_panels::{
    AgentSettingsKitPanel, AssetCenterKitPanel, EditorChromeKitBar, EditorKitHostMount,
    EditorKitShell, GitKitPanel, HomeWorkspaceKitPanel, KitShellSurface, MotionTimelineKitPanel,
    OverlaysModalsKitLayer, SlidesDeckKitPanel,
};
use op_editor_ui::{Density, Theme, UiPreferences};

#[test]
fn editor_kit_shell_renders_all_fourteen_panel_families_and_overlays() {
    let editor = EditorState::sample();
    let prefs = UiPreferences {
        density: Density::Touch,
        prefers_high_contrast: true,
        prefers_reduced_motion: false,
        text_scale_factor: 1.0,
    };

    let mut cx = TestAppContext::new(1280.0, 820.0);
    let shell = cx.new_entity(|ctx| {
        EditorKitShell::from_editor(&editor, prefs, ctx).expect("build EditorKitShell")
    });
    cx.mount_root_view(&shell);

    // Surface 1: DesignCanvas (Chrome + Layers + DockWorkbench + Inspector).
    let s1 = cx.render_frame().expect("render DesignCanvas surface");
    assert!(s1.bounds("op-kit-shell").is_some());
    assert!(s1.bounds("op-kit-editor-toolbar").is_some());
    assert!(s1.bounds("op-kit-editor-statusbar").is_some());
    assert!(s1.bounds("op-kit-layers-panel").is_some());
    assert!(s1.bounds("op-kit-dock-workbench").is_some());
    assert!(s1.bounds("op-kit-inspector-panel").is_some());

    // Surface 2: StudioAndAssets (HomeWorkspace + PreviewDsl + AssetCenter).
    cx.update_entity(&shell, |s, ctx| {
        s.set_surface(KitShellSurface::StudioAndAssets, ctx);
    });
    let s2 = cx.render_frame().expect("render StudioAndAssets surface");
    assert!(s2.bounds("op-kit-home-workspace-panel").is_some());
    assert!(s2.bounds("op-kit-preview-panel").is_some());
    assert!(s2.bounds("op-kit-asset-center-panel").is_some());

    // Surface 3: TokensExportAi (Variables + AI Chat + Export).
    cx.update_entity(&shell, |s, ctx| {
        s.set_surface(KitShellSurface::TokensExportAi, ctx);
    });
    let s3 = cx.render_frame().expect("render TokensExportAi surface");
    assert!(s3.bounds("op-kit-variables-panel").is_some());
    assert!(s3.bounds("op-kit-ai-chat-panel").is_some());
    assert!(s3.bounds("op-kit-export-panel").is_some());

    // Surface 4: DevMotionSlides (AgentSettings + Git + SlidesDeck + MotionTimeline).
    cx.update_entity(&shell, |s, ctx| {
        s.set_surface(KitShellSurface::DevMotionSlides, ctx);
    });
    let s4 = cx.render_frame().expect("render DevMotionSlides surface");
    assert!(s4.bounds("op-kit-agent-settings-panel").is_some());
    assert!(s4.bounds("op-kit-git-panel").is_some());
    assert!(s4.bounds("op-kit-slides-deck-panel").is_some());
    assert!(s4.bounds("op-kit-motion-timeline-panel").is_some());

    // Overlays & Command Palette Portal surfaces (DropdownMenu, Popover, Dialog, Sheet, ToastStack).
    let overlays = cx.read_entity(&shell, |s| s.overlays.clone());
    let palette = cx.read_entity(&shell, |s| s.command_palette.clone());
    let dock = cx.read_entity(&shell, |s| s.dock.clone());
    cx.update_entity(&overlays, |o, ctx| {
        o.open_file_menu(jian_ui::Point2D::new(24.0, 48.0), ctx);
        o.collab_open = true;
        o.import_modal_open = true;
        o.mobile_sheet_open = true;
        ctx.notify();
    });
    cx.update_entity(&palette, |p, ctx| p.open(ctx));
    cx.update_entity(&dock, |d, ctx| {
        d.push_toast("Wave 7 unified kit shell live", ToastKind::Success, ctx);
    });
    cx.update_entity(&shell, |s, ctx| {
        s.set_surface(KitShellSurface::DesignCanvas, ctx);
    });
    let s5 = cx.render_frame().expect("render shell with all portals");
    assert!(s5.deferred_portal_count >= 4);
    assert!(s5
        .a11y_tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Dialog));
    assert!(s5
        .a11y_tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Toolbar));
    assert!(s5
        .a11y_tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Alert));
}

#[test]
fn editor_kit_host_mount_syncs_theme_density_and_paints_via_bridge() {
    let mut editor = EditorState::sample();
    let mut mount = EditorKitHostMount::from_editor(&editor).expect("mount EditorKitHostMount");
    assert_eq!(mount.density(), Density::Default);

    // Flip to Light + High Contrast and verify WCAG AAA theme tokens update.
    editor.editor_ui.theme_mode = ThemeMode::Light;
    let hc = mount.set_high_contrast(true, &editor);
    assert_eq!(hc.mode, jian_kit::ThemeMode::HighContrastLight);
    assert!(hc.meets_wcag_aaa_palette());

    // Paint directly through `jian_kit::paint_view_into` into a counting painter.
    let mut recorder = CountingBackend::default();
    let out = mount
        .paint_into(&mut recorder, Rect::xywh(0.0, 0.0, 1280.0, 760.0))
        .expect("paint EditorKitHostMount");
    assert!(out
        .element_bounds
        .contains_key(&jian_ui::ElementId::from("op-kit-shell")));
    assert!(recorder.draw_calls > 0);
}

#[derive(Default)]
struct CountingBackend {
    draw_calls: usize,
}

impl op_editor_ui::RenderBackend for CountingBackend {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {
        self.draw_calls += 1;
    }
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {
        self.draw_calls += 1;
    }
    fn draw_text(&mut self, _: &op_editor_ui::TextLayout, _: op_editor_ui::Point2D) {
        self.draw_calls += 1;
    }
    fn clip_rect(&mut self, _: Rect) {}
    fn stroke_line(
        &mut self,
        _: op_editor_ui::Point2D,
        _: op_editor_ui::Point2D,
        _: Color,
        _: f32,
    ) {
        self.draw_calls += 1;
    }
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {
        self.draw_calls += 1;
    }
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {
        self.draw_calls += 1;
    }
    fn stroke_svg_path(&mut self, _: &str, _: op_editor_ui::Point2D, _: f32, _: Color, _: f32) {
        self.draw_calls += 1;
    }
    fn save(&mut self) {}
    fn restore(&mut self) {}
    fn translate(&mut self, _: op_editor_ui::Point2D) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn all_wave7_kit_panels_and_shell_render_non_blank_on_headless_wgpu() {
    let editor = EditorState::sample();
    let kit_theme = Theme::dark().to_jian_kit_theme(Density::Default, false);

    // Verify all 4 surfaces of EditorKitShell render non-blank frames on headless wgpu.
    let mut cx = TestAppContext::new(1280.0, 780.0);
    let shell = cx.new_entity(|ctx| {
        EditorKitShell::from_editor(&editor, UiPreferences::default(), ctx)
            .expect("build EditorKitShell")
    });
    cx.mount_root_view(&shell);

    for surface in [
        KitShellSurface::DesignCanvas,
        KitShellSurface::StudioAndAssets,
        KitShellSurface::TokensExportAi,
        KitShellSurface::DevMotionSlides,
    ] {
        cx.update_entity(&shell, |s, ctx| s.set_surface(surface, ctx));
        let (snap, frame) = cx
            .render_wgpu_rgba8(Color::rgb_u8(0, 0, 0))
            .expect("headless wgpu shell frame");
        assert!(snap.bounds("op-kit-shell").is_some());
        assert!(
            frame
                .rgba8
                .chunks_exact(4)
                .any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20),
            "headless wgpu frame for {surface:?} must not be blank"
        );
    }

    // Spot-check individual new sibling panels standalone too.
    for make in [0u8, 1, 2, 3, 4, 5, 6] {
        let mut pcx = TestAppContext::new(420.0, 480.0);
        match make {
            0 => {
                let v = pcx
                    .new_entity(|ctx| AgentSettingsKitPanel::from_editor(&editor, kit_theme, ctx));
                pcx.mount_root_view(&v);
            }
            1 => {
                let v = pcx.new_entity(|ctx| GitKitPanel::from_editor(&editor, kit_theme, ctx));
                pcx.mount_root_view(&v);
            }
            2 => {
                let v = pcx
                    .new_entity(|ctx| MotionTimelineKitPanel::from_editor(&editor, kit_theme, ctx));
                pcx.mount_root_view(&v);
            }
            3 => {
                let v =
                    pcx.new_entity(|ctx| SlidesDeckKitPanel::from_editor(&editor, kit_theme, ctx));
                pcx.mount_root_view(&v);
            }
            4 => {
                let v = pcx
                    .new_entity(|ctx| HomeWorkspaceKitPanel::from_editor(&editor, kit_theme, ctx));
                pcx.mount_root_view(&v);
            }
            5 => {
                let v =
                    pcx.new_entity(|ctx| AssetCenterKitPanel::from_editor(&editor, kit_theme, ctx));
                pcx.mount_root_view(&v);
            }
            _ => {
                let v =
                    pcx.new_entity(|ctx| EditorChromeKitBar::from_editor(&editor, kit_theme, ctx));
                pcx.mount_root_view(&v);
            }
        }
        let (_, frame) = pcx
            .render_wgpu_rgba8(Color::rgb_u8(0, 0, 0))
            .expect("standalone Wave 7 kit panel wgpu frame");
        assert!(frame
            .rgba8
            .chunks_exact(4)
            .any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20));
    }

    // Verify OverlaysModalsKitLayer renders its portals cleanly on headless wgpu.
    let mut ocx = TestAppContext::new(1024.0, 640.0);
    let overlays =
        ocx.new_entity(|ctx| OverlaysModalsKitLayer::from_editor(&editor, kit_theme, ctx));
    ocx.mount_root_view(&overlays);
    ocx.update_entity(&overlays, |o, ctx| {
        o.import_modal_open = true;
        ctx.notify();
    });
    let (_, oframe) = ocx
        .render_wgpu_rgba8(Color::rgb_u8(0, 0, 0))
        .expect("overlays wgpu frame");
    assert!(oframe
        .rgba8
        .chunks_exact(4)
        .any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20));
}

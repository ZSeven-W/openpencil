//! Integration tests for `op_editor_ui::kit_panels` and the `Theme` / `Density`
//! bridges into `jian-ui` and `jian-kit` via `jian_ui::TestAppContext` + headless `wgpu`.

use jian_ui::accesskit::Role;
use jian_ui::{Color, Rect, TestAppContext};
use op_editor_core::{EditorState, ThemeMode};
use op_editor_ui::kit_panels::{
    CommandPaletteOverlay, EditorKitWorkbench, InspectorTab, LayersTreePanel, PreviewDslPanel,
    PropertyInspectorPanel,
};
use op_editor_ui::{Density, Theme, UiPreferences};

fn center_of(rect: Rect) -> (f32, f32) {
    (
        rect.origin.x + rect.size.x * 0.5,
        rect.origin.y + rect.size.y * 0.5,
    )
}

#[test]
fn theme_density_and_preferences_bridge_preserves_wcag_aaa_and_touch_targets() {
    assert_eq!(
        Density::Compact.to_jian_kit_density(),
        jian_kit::Density::Compact
    );
    assert_eq!(
        Density::Default.to_jian_kit_density(),
        jian_kit::Density::Default
    );
    assert_eq!(
        Density::Touch.to_jian_kit_density(),
        jian_kit::Density::Touch
    );
    assert_eq!(
        Density::from_jian_kit_density(jian_kit::Density::Touch),
        Density::Touch
    );

    let touch_prefs = UiPreferences {
        density: Density::Touch,
        prefers_high_contrast: true,
        prefers_reduced_motion: true,
        text_scale_factor: 1.5,
    };
    let a11y = touch_prefs.to_jian_a11y_preferences();
    assert!(a11y.prefers_high_contrast);
    assert!(a11y.prefers_reduced_motion);
    assert!((a11y.text_scale_factor - 1.5).abs() < 0.001);

    let hc_dark = touch_prefs.to_jian_kit_theme(ThemeMode::Dark);
    let hc_light = touch_prefs.to_jian_kit_theme(ThemeMode::Light);
    assert_eq!(hc_dark.mode, jian_kit::ThemeMode::HighContrastDark);
    assert_eq!(hc_light.mode, jian_kit::ThemeMode::HighContrastLight);
    assert!(hc_dark.meets_wcag_aaa_palette());
    assert!(hc_light.meets_wcag_aaa_palette());
    assert_eq!(hc_dark.focus_ring_width, 2.0);
    assert_eq!(hc_light.focus_ring_width, 2.0);
    assert!(hc_dark.density.min_hit_target() >= 44.0);
    assert_eq!(hc_dark.density.canvas_handle_radius(), 22.0);
}

#[test]
fn layers_tree_panel_renders_editor_hierarchy_and_syncs_selection() {
    let mut editor = EditorState::sample();
    let kit_theme = Theme::dark().to_jian_kit_theme(Density::Default, false);

    let mut cx = TestAppContext::new(360.0, 520.0);
    let panel = cx.new_entity(|ctx| LayersTreePanel::from_editor(&editor, kit_theme, ctx));
    let snap = cx.render_view(&panel).expect("render layers panel");

    assert!(snap.bounds("op-kit-layers-panel").is_some());
    assert!(snap.bounds("op-kit-layers-tree").is_some());
    assert!(cx.read_entity(&panel, |p| p.node_count) >= 1);
    assert!(snap
        .a11y_tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Region && node.label() == Some("Layers Panel")));

    let first_id = editor.active_children()[0].base_id().to_owned();
    cx.update_entity(&panel, |p, ctx| p.select_node(Some(first_id.clone()), ctx));
    assert!(panel
        .read(&cx.app)
        .apply_selection_to_editor(&mut editor, &cx.app));
    assert_eq!(editor.selection.anchor.as_str(), first_id);
}

#[test]
fn property_inspector_panel_handles_tabs_scrub_color_select_and_buttons() {
    let editor = EditorState::sample();
    let kit_theme = Theme::dark().to_jian_kit_theme(Density::Default, false);

    let mut cx = TestAppContext::new(420.0, 760.0);
    let panel = cx.new_entity(|ctx| PropertyInspectorPanel::from_editor(&editor, kit_theme, ctx));
    let snap = cx.render_view(&panel).expect("render inspector");

    assert!(snap.bounds("op-kit-inspector-panel").is_some());
    assert!(snap.bounds("op-kit-inspector-tabs").is_some());
    assert!(snap.bounds("op-kit-scrub-x").is_some());
    assert!(snap.bounds("op-kit-scrub-y").is_some());
    assert!(snap.bounds("op-kit-scrub-opacity").is_some());
    assert!(snap.bounds("op-kit-fill-color").is_some());
    assert!(snap.bounds("op-kit-blend-select").is_some());
    assert!(snap.bounds("op-kit-inspector-accordion").is_some());
    assert!(snap.bounds("op-kit-inspector-apply").is_some());
    assert!(snap.bounds("op-kit-inspector-reset").is_some());

    // Click Apply button and verify reactive entity update.
    let (ax, ay) = center_of(snap.bounds("op-kit-inspector-apply").unwrap());
    assert!(cx.click(ax, ay));
    assert_eq!(cx.read_entity(&panel, |p| p.apply_clicks), 1);

    // Mutate ScrubInput & reset via Reset button.
    let scrub_x = cx.read_entity(&panel, |p| p.scrub_x.clone());
    cx.update_entity(&scrub_x, |s, ctx| {
        s.set_value(240.0);
        ctx.notify();
    });
    assert_eq!(cx.read_entity(&scrub_x, |s| s.value()), 240.0);

    let (rx, ry) = center_of(snap.bounds("op-kit-inspector-reset").unwrap());
    assert!(cx.click(rx, ry));
    let _ = cx.render_frame().expect("post-reset frame");
    assert_eq!(cx.read_entity(&panel, |p| p.reset_clicks), 1);
    assert_eq!(cx.read_entity(&scrub_x, |s| s.value()), 0.0);

    // Switch tab to Export and verify tab state updates.
    let tabs = cx.read_entity(&panel, |p| p.tabs.clone());
    cx.update_entity(&tabs, |t, ctx| {
        t.select(2).expect("select Export tab");
        ctx.notify();
    });
    assert_eq!(
        cx.read_entity(&panel, |p| p.active_tab(&cx.app)),
        InspectorTab::Export
    );
}

#[test]
fn command_palette_overlay_opens_modal_dialog_executes_and_dismisses() {
    let kit_theme = Theme::high_contrast_dark().to_jian_kit_theme(Density::Touch, true);

    let mut cx = TestAppContext::new(960.0, 640.0);
    let palette = cx.new_entity(|ctx| CommandPaletteOverlay::with_default_commands(kit_theme, ctx));
    cx.mount_root_view(&palette);

    let closed_snap = cx.render_frame().expect("closed palette");
    assert_eq!(closed_snap.deferred_portal_count, 0);

    cx.update_entity(&palette, |p, ctx| {
        p.open(ctx);
        p.select_command("export-pdf", ctx)
            .expect("select export-pdf");
    });
    let open_snap = cx.render_frame().expect("open palette");
    assert!(open_snap.deferred_portal_count >= 1);
    assert!(open_snap
        .a11y_tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Dialog));

    // Touch density enforces >= 44px button height on the primary Run Command button.
    let run_bounds = open_snap
        .bounds("op-kit-command-run")
        .expect("run command button bounds");
    assert!(
        run_bounds.size.y >= 44.0,
        "Touch density must enforce >= 44px button height, got {}",
        run_bounds.size.y
    );

    let (rx, ry) = center_of(run_bounds);
    assert!(cx.click(rx, ry));
    assert!(!cx.read_entity(&palette, |p| p.open));
    assert_eq!(
        cx.read_entity(&palette, |p| p.executed_commands.clone()),
        vec!["export-pdf".to_owned()]
    );
}

#[test]
fn preview_dsl_panel_runs_live_signal_and_hot_reloads_with_state_preserved() {
    let kit_theme = Theme::dark().to_jian_kit_theme(Density::Default, false);

    let mut cx = TestAppContext::new(640.0, 480.0);
    let preview = cx.new_entity(|ctx| {
        PreviewDslPanel::with_default_sample(kit_theme, ctx).expect("build PreviewDslPanel")
    });
    let snap1 = cx.render_view(&preview).expect("initial preview frame");

    assert!(snap1.bounds("op-kit-preview-panel").is_some());
    assert!(snap1.bounds("op-kit-preview-dsl-view").is_some());
    assert!(
        snap1.a11y_tree.nodes.iter().any(|(_, node)| {
            node.role() == Role::Button && node.label() == Some("Increment Preview Counter")
        }),
        "expected projected .op button semantics in AccessKit tree"
    );

    // Click inside embedded `.op` CTA button at local (20..220, 60..108).
    let dsl_rect = snap1.bounds("op-kit-preview-dsl-view").unwrap();
    assert!(cx.click(dsl_rect.origin.x + 100.0, dsl_rect.origin.y + 84.0));
    assert_eq!(
        cx.read_entity(&preview, |p| p.read_app_number("clicks", &cx.app)),
        1.0
    );
    assert!(cx.read_entity(&preview, |p| p.op_notify_count) >= 1);

    // Click Rust `jian-kit` "Hot Reload .op" button and confirm `$app.clicks == 1.0` survives.
    let (rx, ry) = center_of(snap1.bounds("op-kit-preview-reload").unwrap());
    assert!(cx.click(rx, ry));
    let snap2 = cx.render_frame().expect("post hot-reload frame");
    assert!(cx.read_entity(&preview, |p| p.is_v2));
    assert_eq!(
        cx.read_entity(&preview, |p| p.read_app_number("clicks", &cx.app)),
        1.0
    );
    assert!(
        snap2.a11y_tree.nodes.iter().any(|(_, node)| {
            node.role() == Role::Button && node.label() == Some("Increment Preview Counter V2")
        }),
        "expected hot-reloaded V2 .op button semantics"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn workbench_renders_all_four_kit_panels_on_headless_wgpu() {
    let editor = EditorState::sample();
    let prefs = UiPreferences {
        density: Density::Default,
        prefers_high_contrast: false,
        prefers_reduced_motion: false,
        text_scale_factor: 1.0,
    };

    let mut cx = TestAppContext::new(1120.0, 740.0);
    let workbench = cx.new_entity(|ctx| {
        EditorKitWorkbench::from_editor(&editor, prefs, ctx).expect("build EditorKitWorkbench")
    });
    cx.mount_root_view(&workbench);

    // Open command palette so all 4 panels (including Portal Dialog) paint on GPU.
    let palette = cx.read_entity(&workbench, |w| w.command_palette.clone());
    cx.update_entity(&palette, |p, ctx| p.open(ctx));

    let (snap, frame) = cx
        .render_wgpu_rgba8(Color::rgb_u8(0, 0, 0))
        .expect("headless wgpu workbench render");
    assert_eq!(frame.width, 1120);
    assert_eq!(frame.height, 740);
    assert!(snap.bounds("op-kit-layers-panel").is_some());
    assert!(snap.bounds("op-kit-preview-panel").is_some());
    assert!(snap.bounds("op-kit-inspector-panel").is_some());
    assert!(snap.deferred_portal_count >= 1);
    assert!(
        frame
            .rgba8
            .chunks_exact(4)
            .any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20),
        "headless wgpu workbench frame must not be blank"
    );
}

trait NodeBaseIdExt {
    fn base_id(&self) -> &str;
}

impl NodeBaseIdExt for jian_ops_schema::node::PenNode {
    fn base_id(&self) -> &str {
        use op_editor_core::pen_node_ext::PenNodeExt;
        &self.base().id
    }
}

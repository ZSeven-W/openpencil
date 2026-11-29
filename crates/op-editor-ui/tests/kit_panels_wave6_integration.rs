//! Wave 6 integration tests for the four new `op_editor_ui::kit_panels` views
//! (`VariablesKitPanel`, `ExportKitPanel`, `AiChatKitPanel`, and
//! `EditorDockWorkbench`) on `jian_ui::TestAppContext` and native headless `wgpu`.

use jian_kit::ToastKind;
use jian_ui::accesskit::Role;
use jian_ui::{Color, Rect, TestAppContext};
use op_editor_core::chat::ChatMessage;
use op_editor_core::EditorState;
use op_editor_ui::kit_panels::{
    AiChatKitPanel, EditorDockWorkbench, ExportFormat, ExportKitPanel, VariablesKitPanel,
};
use op_editor_ui::{Density, Theme, UiPreferences};

fn center_of(rect: Rect) -> (f32, f32) {
    (
        rect.origin.x + rect.size.x * 0.5,
        rect.origin.y + rect.size.y * 0.5,
    )
}

#[test]
fn variables_kit_panel_filters_adds_and_syncs_tokens_to_editor() {
    let mut editor = EditorState::sample();
    let kit_theme = Theme::dark().to_jian_kit_theme(Density::Default, false);

    let mut cx = TestAppContext::new(420.0, 640.0);
    let panel = cx.new_entity(|ctx| VariablesKitPanel::from_editor(&editor, kit_theme, ctx));
    let snap = cx.render_view(&panel).expect("render VariablesKitPanel");

    assert!(snap.bounds("op-kit-variables-panel").is_some());
    assert!(snap.bounds("op-kit-variables-search").is_some());
    assert!(snap.bounds("op-kit-variables-scroll").is_some());
    assert!(snap.bounds("op-kit-variables-kind").is_some());
    assert!(snap.bounds("op-kit-variables-add").is_some());
    assert!(snap.bounds("op-kit-variables-swatch").is_some());
    assert!(snap
        .a11y_tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Region && node.label() == Some("Variables Panel")));

    let initial_len = cx.read_entity(&panel, |p| p.rows.len());
    let (ax, ay) = center_of(snap.bounds("op-kit-variables-add").unwrap());
    assert!(cx.click(ax, ay));
    let _ = cx.render_frame().expect("post-add frame");
    assert_eq!(cx.read_entity(&panel, |p| p.rows.len()), initial_len + 1);
    assert_eq!(cx.read_entity(&panel, |p| p.add_clicks), 1);

    // Filter rows via search input.
    let search = cx.read_entity(&panel, |p| p.search.clone());
    cx.update_entity(&search, |st, sctx| {
        st.set_value("token.color_");
        sctx.notify();
    });
    assert_eq!(
        cx.read_entity(&panel, |p| p.filtered_rows(&cx.app).len()),
        1
    );

    // Sync added tokens back to EditorState.doc.variables.
    panel.read(&cx.app).sync_to_editor(&mut editor);
    assert!(editor
        .doc
        .variables
        .as_ref()
        .is_some_and(|vars| vars.len() > initial_len));
}

#[test]
fn export_kit_panel_updates_format_scale_quality_and_records_spec() {
    let editor = EditorState::sample();
    let kit_theme = Theme::dark().to_jian_kit_theme(Density::Default, false);

    let mut cx = TestAppContext::new(420.0, 520.0);
    let panel = cx.new_entity(|ctx| ExportKitPanel::from_editor(&editor, kit_theme, ctx));
    let snap = cx.render_view(&panel).expect("render ExportKitPanel");

    assert!(snap.bounds("op-kit-export-panel").is_some());
    assert!(snap.bounds("op-kit-export-format-tabs").is_some());
    assert!(snap.bounds("op-kit-export-scale").is_some());
    assert!(snap.bounds("op-kit-export-quality").is_some());
    assert!(snap.bounds("op-kit-export-run").is_some());
    assert!(snap
        .a11y_tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Region && node.label() == Some("Export Panel")));

    // Switch format tab to WebP, scale to 3x, quality to 80%.
    let tabs = cx.read_entity(&panel, |p| p.format_tabs.clone());
    let scale = cx.read_entity(&panel, |p| p.scale_select.clone());
    let quality = cx.read_entity(&panel, |p| p.quality_scrub.clone());
    cx.update_entity(&tabs, |t, tctx| {
        t.select(1).expect("select WebP tab");
        tctx.notify();
    });
    cx.update_entity(&scale, |s, sctx| {
        s.select_index(2).expect("select 3x scale");
        sctx.notify();
    });
    cx.update_entity(&quality, |q, qctx| {
        q.set_value(80.0);
        qctx.notify();
    });
    let snap2 = cx.render_frame().expect("re-render ExportKitPanel");
    let (ex, ey) = center_of(snap2.bounds("op-kit-export-run").unwrap());
    assert!(cx.click(ex, ey));

    let specs = cx.read_entity(&panel, |p| p.exported_specs.clone());
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].format, ExportFormat::WebP);
    assert_eq!(specs[0].scale, 3.0);
    assert_eq!(specs[0].quality_percent, 80);
}

#[test]
fn ai_chat_kit_panel_renders_markdown_transcript_and_submits_prompts() {
    let mut editor = EditorState::sample();
    editor.chat.messages.push(ChatMessage::assistant(
        "### Ready\nUse `auto-layout` for responsive cards.",
    ));
    let kit_theme = Theme::dark().to_jian_kit_theme(Density::Default, false);

    let mut cx = TestAppContext::new(420.0, 560.0);
    let panel = cx.new_entity(|ctx| AiChatKitPanel::from_editor(&editor, kit_theme, ctx));
    let snap = cx.render_view(&panel).expect("render AiChatKitPanel");

    assert!(snap.bounds("op-kit-ai-chat-panel").is_some());
    assert!(snap.bounds("op-kit-chat-scroll").is_some());
    assert!(snap.bounds("op-kit-chat-input").is_some());
    assert!(snap.bounds("op-kit-chat-send").is_some());
    assert!(snap
        .a11y_tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Region && node.label() == Some("AI Chat Panel")));
    assert!(
        snap.a11y_tree
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::Document),
        "expected Markdown document role in AI chat transcript"
    );

    // Populate prompt input and click Send.
    let prompt = cx.read_entity(&panel, |p| p.prompt.clone());
    cx.update_entity(&prompt, |st, pctx| {
        st.set_value("Add a **dark mode** hero banner");
        pctx.notify();
    });
    let (sx, sy) = center_of(snap.bounds("op-kit-chat-send").unwrap());
    assert!(cx.click(sx, sy));
    let _ = cx.render_frame().expect("post-send frame");

    assert_eq!(cx.read_entity(&panel, |p| p.sent_count), 1);
    assert_eq!(cx.read_entity(&panel, |p| p.messages.len()), 2);
    assert_eq!(cx.read_entity(&prompt, |st| st.value().to_owned()), "");

    // Clear transcript via Clear button.
    let (cx_btn, cy_btn) = center_of(snap.bounds("op-kit-chat-clear").unwrap());
    assert!(cx.click(cx_btn, cy_btn));
    let _ = cx.render_frame().expect("post-clear frame");
    assert!(cx.read_entity(&panel, |p| p.messages.is_empty()));
}

#[test]
fn editor_dock_workbench_composes_dock_split_canvas_and_toast_announcements() {
    let editor = EditorState::sample();
    let touch_prefs = UiPreferences {
        density: Density::Touch,
        prefers_high_contrast: true,
        prefers_reduced_motion: false,
        text_scale_factor: 1.0,
    };

    let mut cx = TestAppContext::new(1200.0, 760.0);
    let wb = cx.new_entity(|ctx| EditorDockWorkbench::from_editor(&editor, touch_prefs, ctx));
    cx.mount_root_view(&wb);

    cx.update_entity(&wb, |w, ctx| {
        w.push_toast("Exported hero.webp (2x)", ToastKind::Success, ctx);
        w.activate_dock_panel(true, "right-rail", 2, ctx)
            .expect("activate AI Chat dock panel");
    });
    let snap = cx.render_frame().expect("render EditorDockWorkbench");

    assert!(snap.bounds("op-kit-dock-workbench").is_some());
    assert!(snap.bounds("op-kit-dock-outer-split").is_some());
    assert!(snap.bounds("op-kit-dock-inner-split").is_some());
    assert!(snap.bounds("op-kit-dock-left").is_some());
    assert!(snap.bounds("op-kit-dock-right").is_some());
    assert!(snap.bounds("op-kit-dock-canvas").is_some());
    assert!(snap.deferred_portal_count >= 1);
    assert!(snap
        .a11y_tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Canvas));
    assert!(snap
        .a11y_tree
        .nodes
        .iter()
        .any(|(_, node)| node.role() == Role::Alert));

    let canvas = cx.read_entity(&wb, |w| w.canvas.clone());
    assert_eq!(cx.read_entity(&canvas, |c| c.handle_hit_radius()), 22.0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn wave6_kit_panels_and_dock_workbench_render_non_blank_on_headless_wgpu() {
    let editor = EditorState::sample();
    let kit_theme = Theme::dark().to_jian_kit_theme(Density::Default, false);

    // 1. EditorDockWorkbench on headless wgpu.
    let mut cx_wb = TestAppContext::new(1120.0, 700.0);
    let wb = cx_wb
        .new_entity(|ctx| EditorDockWorkbench::from_editor(&editor, UiPreferences::default(), ctx));
    cx_wb.mount_root_view(&wb);
    cx_wb.update_entity(&wb, |w, ctx| {
        w.push_toast("Workspace ready", ToastKind::Info, ctx);
    });
    let (snap_wb, frame_wb) = cx_wb
        .render_wgpu_rgba8(Color::rgb_u8(0, 0, 0))
        .expect("headless wgpu EditorDockWorkbench");
    assert!(snap_wb.bounds("op-kit-dock-canvas").is_some());
    assert!(frame_wb
        .rgba8
        .chunks_exact(4)
        .any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20));

    // 2. AiChatKitPanel on headless wgpu.
    let mut cx_chat = TestAppContext::new(420.0, 560.0);
    let chat = cx_chat.new_entity(|ctx| AiChatKitPanel::from_editor(&editor, kit_theme, ctx));
    cx_chat.mount_root_view(&chat);
    let (_, frame_chat) = cx_chat
        .render_wgpu_rgba8(Color::rgb_u8(0, 0, 0))
        .expect("headless wgpu AiChatKitPanel");
    assert!(frame_chat
        .rgba8
        .chunks_exact(4)
        .any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20));

    // 3. VariablesKitPanel + ExportKitPanel on headless wgpu.
    let mut cx_var = TestAppContext::new(420.0, 620.0);
    let vars = cx_var.new_entity(|ctx| VariablesKitPanel::from_editor(&editor, kit_theme, ctx));
    cx_var.mount_root_view(&vars);
    let (_, frame_var) = cx_var
        .render_wgpu_rgba8(Color::rgb_u8(0, 0, 0))
        .expect("headless wgpu VariablesKitPanel");
    assert!(frame_var
        .rgba8
        .chunks_exact(4)
        .any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20));

    let mut cx_exp = TestAppContext::new(420.0, 480.0);
    let exp = cx_exp.new_entity(|ctx| ExportKitPanel::from_editor(&editor, kit_theme, ctx));
    cx_exp.mount_root_view(&exp);
    let (_, frame_exp) = cx_exp
        .render_wgpu_rgba8(Color::rgb_u8(0, 0, 0))
        .expect("headless wgpu ExportKitPanel");
    assert!(frame_exp
        .rgba8
        .chunks_exact(4)
        .any(|px| px[0] > 20 || px[1] > 20 || px[2] > 20));
}

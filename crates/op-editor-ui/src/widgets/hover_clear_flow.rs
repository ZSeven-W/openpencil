//! Shared hover-clearing ladders and layer-panel hover resolution for native
//! and web widget hosts.
//!
//! Consolidates the "clear every hover surface painted below tier X" sequences
//! that `op-host-native/src/widget_host/geometry.rs` and
//! `op-host-web/src/widget_host/hover_clear.rs` previously duplicated.

use op_editor_core::EditorState;

use crate::widgets::{LayerPanel, LayerPanelHit};
use crate::{Point2D, Rect};

/// Clear hovered layer and page indices. Returns whether anything changed.
pub fn clear_layer_panel_hover(state: &mut EditorState) -> bool {
    let ui = &mut state.editor_ui;
    let cleared_layer = ui.hovered_layer_id.take().is_some();
    let cleared_page = ui.hovered_page_index.take().is_some();
    cleared_layer || cleared_page
}

/// Update `hovered_layer_id` and `hovered_page_index` from a [`LayerPanel`]
/// hit-test result. Returns whether either hover field changed.
pub fn apply_layer_panel_hover(
    state: &mut EditorState,
    panel: Option<(&LayerPanel, Rect, Point2D)>,
) -> bool {
    let (new_layer, new_page) = match panel.and_then(|(p, rect, pt)| p.hit_test(rect, pt)) {
        Some(
            LayerPanelHit::Layer(id)
            | LayerPanelHit::ToggleHidden(id)
            | LayerPanelHit::ToggleLocked(id)
            | LayerPanelHit::ToggleCollapsed(id),
        ) => (Some(id), None),
        Some(LayerPanelHit::Page(idx) | LayerPanelHit::DeletePage(idx)) => (None, Some(idx)),
        _ => (None, None),
    };
    let changed = new_layer != state.editor_ui.hovered_layer_id
        || new_page != state.editor_ui.hovered_page_index;
    if changed {
        state.editor_ui.hovered_layer_id = new_layer;
        state.editor_ui.hovered_page_index = new_page;
    }
    changed
}

/// Clear hover feedback below the collaboration popover while preserving the
/// popover's own active control. `include_native_chrome` clears desktop-only
/// fields (compositing picker, traffic lights, Git panel hovers).
pub fn clear_hover_below_collab_panel(
    state: &mut EditorState,
    include_native_chrome: bool,
) -> bool {
    let mut changed = false;
    {
        let ui = &mut state.editor_ui;
        changed |= ui.canvas_hover_node.take().is_some();
        changed |= ui.hovered_layer_id.take().is_some();
        changed |= ui.hovered_page_index.take().is_some();
        changed |= ui.file_menu.hover.take().is_some();
        changed |= ui.export_quick_menu_hover.take().is_some();
        changed |= ui.locale_picker.hover.take().is_some();
        changed |= ui.shape_picker.hover.take().is_some();
        changed |= ui.fill_type_picker.hover.take().is_some();
        if include_native_chrome {
            changed |= ui.compositing_picker.hover.take().is_some();
        }
        changed |= ui.toolbar_hover.take().is_some();
        changed |= ui.align_toolbar_hover.take().is_some();
        changed |= ui.statusbar_hover.take().is_some();
        changed |= ui.topbar_button_hover.take().is_some();
        if include_native_chrome {
            changed |= std::mem::take(&mut ui.topbar_traffic_hover);
        }
        changed |= ui.chat_model_picker.hover.take().is_some();
        changed |= ui.chat_header_hover.take().is_some();
        changed |= ui.chat_tab_hover.take().is_some();
        changed |= ui.chat_design_block_hover.take().is_some();
        changed |= ui.chat_footer_hover.take().is_some();
        changed |= ui.clear_chat_style_chip_hover();
        changed |= ui.chat_example_hover.take().is_some();
        changed |= ui.parallel_agents_picker_hover.take().is_some();
        changed |= ui.export_picker_hover.take().is_some();
        changed |= ui.variables_panel_hover.take().is_some();
        changed |= ui.variables_preset_menu_hover.take().is_some();
        changed |= ui.property_action_hover.take().is_some();
        changed |= ui.property_tab_hover.take().is_some();
        if include_native_chrome {
            let git = &mut ui.git_panel;
            changed |= git.empty_hovered_card.take().is_some();
            changed |= std::mem::take(&mut git.branch_button_hovered);
            changed |= git.button_hover.take().is_some();
            changed |= git.tracked_picker.hover.take().is_some();
            changed |= git.branch_picker_menu.hover.take().is_some();
            changed |= git.overflow_menu.hover.take().is_some();
        }
    }
    changed |= state.codegen.framework_hover.take().is_some();
    changed |= state.codegen.action_hover.take().is_some();
    changed
}

/// Clear hover feedback painted below the regular Chat panel.
pub fn clear_hover_below_chat_panel(state: &mut EditorState, include_topbar: bool) -> bool {
    let mut changed = false;
    {
        let ui = &mut state.editor_ui;
        changed |= ui.canvas_hover_node.take().is_some();
        changed |= ui.hovered_layer_id.take().is_some();
        changed |= ui.hovered_page_index.take().is_some();
        changed |= ui.toolbar_hover.take().is_some();
        changed |= ui.variables_panel_hover.take().is_some();
        changed |= ui.variables_preset_menu_hover.take().is_some();
        changed |= ui.property_action_hover.take().is_some();
        changed |= ui.property_tab_hover.take().is_some();
        changed |= ui.fill_type_picker.hover.take().is_some();
        if include_topbar {
            changed |= ui.topbar_button_hover.take().is_some();
            changed |= std::mem::take(&mut ui.topbar_traffic_hover);
        }
    }
    changed |= state.codegen.framework_hover.take().is_some();
    changed |= state.codegen.action_hover.take().is_some();
    changed
}

/// Clear Chat's own hover feedback plus every surface painted below Chat.
pub fn clear_chat_and_lower_hover(state: &mut EditorState, include_topbar: bool) -> bool {
    let mut changed = false;
    {
        let ui = &mut state.editor_ui;
        changed |= ui.collab.panel.hover.take().is_some();
        changed |= ui.chat_model_picker.hover.take().is_some();
        changed |= ui.chat_header_hover.take().is_some();
        changed |= ui.chat_tab_hover.take().is_some();
        changed |= ui.chat_design_block_hover.take().is_some();
        changed |= ui.chat_footer_hover.take().is_some();
        changed |= ui.clear_chat_style_chip_hover();
        changed |= ui.chat_example_hover.take().is_some();
        changed |= ui.parallel_agents_picker_hover.take().is_some();
    }
    changed | clear_hover_below_chat_panel(state, include_topbar)
}

/// Clear hover feedback painted below a topmost panel or the open chat model
/// picker.
pub fn clear_lower_overlay_hover(
    state: &mut EditorState,
    clear_chat_model_picker: bool,
    include_native_chrome: bool,
    include_statusbar: bool,
) -> bool {
    let mut changed = false;
    {
        let ui = &mut state.editor_ui;
        changed |= ui.canvas_hover_node.take().is_some();
        changed |= ui.hovered_layer_id.take().is_some();
        changed |= ui.hovered_page_index.take().is_some();
        changed |= ui.file_menu.hover.take().is_some();
        changed |= ui.export_quick_menu_hover.take().is_some();
        changed |= ui.locale_picker.hover.take().is_some();
        changed |= ui.shape_picker.hover.take().is_some();
        changed |= ui.fill_type_picker.hover.take().is_some();
        if include_native_chrome {
            changed |= ui.compositing_picker.hover.take().is_some();
        }
        changed |= ui.toolbar_hover.take().is_some();
        changed |= ui.align_toolbar_hover.take().is_some();
        if include_statusbar {
            changed |= ui.statusbar_hover.take().is_some();
        }
        changed |= ui.topbar_button_hover.take().is_some();
        if include_native_chrome {
            changed |= std::mem::take(&mut ui.topbar_traffic_hover);
        }
        changed |= ui.collab.panel.hover.take().is_some();
        if clear_chat_model_picker {
            changed |= ui.chat_model_picker.hover.take().is_some();
        }
        changed |= ui.chat_header_hover.take().is_some();
        changed |= ui.chat_tab_hover.take().is_some();
        changed |= ui.chat_design_block_hover.take().is_some();
        changed |= ui.chat_footer_hover.take().is_some();
        changed |= ui.clear_chat_style_chip_hover();
        changed |= ui.chat_example_hover.take().is_some();
        changed |= ui.parallel_agents_picker_hover.take().is_some();
        changed |= ui.export_picker_hover.take().is_some();
        changed |= ui.variables_panel_hover.take().is_some();
        changed |= ui.variables_preset_menu_hover.take().is_some();
        changed |= ui.property_action_hover.take().is_some();
        changed |= ui.property_tab_hover.take().is_some();
        if let Some(menu) = ui.layer_context_menu.as_mut() {
            changed |= menu.menu.hover.take().is_some();
        }
    }
    if let Some(menu) = state.ui.path_anchor_menu.as_mut() {
        changed |= menu.menu.hover.take().is_some();
    }
    changed |= state.codegen.framework_hover.take().is_some();
    changed |= state.codegen.action_hover.take().is_some();
    changed
}

/// Clear hover surfaces under an open dropdown overlay. When
/// `preserve_property_dropdown_hover` is `true`, property dropdown hover state
/// (`fill_type_picker`, `effect_add_menu`, `compositing_picker`) is preserved.
pub fn clear_hover_under_dropdown_overlay(
    state: &mut EditorState,
    preserve_property_dropdown_hover: bool,
) -> bool {
    let mut changed = false;
    {
        let ui = &mut state.editor_ui;
        changed |= ui.canvas_hover_node.take().is_some();
        changed |= ui.hovered_layer_id.take().is_some();
        changed |= ui.hovered_page_index.take().is_some();
        if !preserve_property_dropdown_hover {
            changed |= ui.fill_type_picker.hover.take().is_some();
            changed |= ui.effect_add_menu_hover.take().is_some();
            changed |= ui.compositing_picker.hover.take().is_some();
        }
        changed |= ui.toolbar_hover.take().is_some();
        changed |= ui.align_toolbar_hover.take().is_some();
        changed |= ui.statusbar_hover.take().is_some();
        changed |= ui.topbar_button_hover.take().is_some();
        changed |= ui.chat_model_picker.hover.take().is_some();
        changed |= ui.chat_header_hover.take().is_some();
        changed |= ui.chat_tab_hover.take().is_some();
        changed |= ui.chat_design_block_hover.take().is_some();
        changed |= ui.chat_footer_hover.take().is_some();
        changed |= ui.clear_chat_style_chip_hover();
        changed |= ui.chat_example_hover.take().is_some();
        changed |= ui.parallel_agents_picker_hover.take().is_some();
        changed |= ui.export_picker_hover.take().is_some();
        changed |= ui.property_action_hover.take().is_some();
        changed |= ui.property_tab_hover.take().is_some();
        if let Some(menu) = ui.layer_context_menu.as_mut() {
            changed |= menu.menu.hover.take().is_some();
        }
    }
    if let Some(menu) = state.ui.path_anchor_menu.as_mut() {
        changed |= menu.menu.hover.take().is_some();
    }
    changed |= state.codegen.framework_hover.take().is_some();
    changed |= state.codegen.action_hover.take().is_some();
    changed
}

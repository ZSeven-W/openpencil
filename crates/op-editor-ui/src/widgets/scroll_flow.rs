//! Panel wheel / trackpad-pan scrolling shared by the native and web
//! widget hosts (their `widget_host/scroll.rs` twins carried these as a
//! verbatim copy-paste run).
//!
//! Each entry point returns `Option<bool>`: `None` when the pointer was
//! not over the surface (the caller keeps looking, and eventually zooms
//! the canvas), `Some(dirty)` when the surface swallowed the event —
//! `dirty` then asks the host to repaint. The panel rects themselves
//! stay host-side because they are derived from host viewport
//! bookkeeping, so callers pass them in.

use op_editor_core::size_class::MobileSheetKind;
use op_editor_core::EditorState;

use crate::util::scroll_by_max;
use crate::widgets::layer_panel::LayerPanel;
use crate::widgets::layer_panel_walkers::{apply_layer_rename, walk, RenameView, WalkCx};
use crate::{Point2D, Rect};

/// Screen rect of the left-hand layer rail — the canonical walk lives
/// in [`crate::widgets::host_canvas_geometry`]; re-exported here so the
/// scroll callers need only one import.
pub fn layer_panel_rect(state: &EditorState, viewport_height: f32) -> Rect {
    crate::widgets::host_canvas_geometry::layer_panel_rect(state, viewport_height)
}

/// Scroll the floating VariablesPanel row list (TS `overflow-y-auto`
/// rows region). The whole panel rect swallows the event so a wheel
/// over its header can't zoom the canvas beneath.
pub fn scroll_variables_panel(
    state: &mut EditorState,
    panel_rect: Option<Rect>,
    point: Point2D,
    delta: Point2D,
) -> Option<bool> {
    if !state.editor_ui.variables_panel_open {
        return None;
    }
    let panel_rect = panel_rect?;
    if !panel_rect.contains(point) {
        return None;
    }
    use crate::widgets::variables_panel::VariablesPanel;
    let panel = VariablesPanel::for_editor(state);
    let columns = panel.columns(panel_rect);
    let offset = (columns.offset - delta.x).clamp(0.0, columns.max);
    let moved = offset != columns.offset;
    state.editor_ui.variables_scroll_x = offset;
    if moved {
        state.editor_ui.variables_variant_menu_value = None;
        state.editor_ui.axis_dropdown_open = None;
    }
    let vertical = scroll_by_max(
        &mut state.editor_ui.variables_scroll,
        -delta.y,
        panel.max_scroll(panel_rect),
    );
    Some(moved || vertical)
}

/// Scroll the floating Design-MD panel body.
pub fn scroll_design_md_panel(
    state: &mut EditorState,
    panel_rect: Option<Rect>,
    point: Point2D,
    delta_y: f32,
) -> Option<bool> {
    let panel_rect = panel_rect?;
    if !panel_rect.contains(point) {
        return None;
    }
    let max = crate::widgets::DesignMdPanel::for_editor(state)?.max_scroll(panel_rect);
    Some(scroll_by_max(
        &mut state.editor_ui.design_md_panel.scroll,
        -delta_y,
        max,
    ))
}

/// Scroll the TopBar locale dropdown. Scrolling always drops the row
/// hover so the highlight can't stick to a row that moved away.
pub fn scroll_locale_picker(
    state: &mut EditorState,
    picker_rect: Rect,
    point: Point2D,
    delta_y: f32,
) -> Option<bool> {
    if !state.editor_ui.locale_picker.open {
        return None;
    }
    if !picker_rect.contains(point) {
        return None;
    }
    let ui = &mut state.editor_ui.locale_picker;
    let next = (ui.scroll.offset - delta_y).clamp(0.0, crate::widgets::LocalePicker::max_scroll());
    let changed = next != ui.scroll.offset || ui.hover.is_some();
    ui.scroll.offset = next;
    ui.hover = None;
    Some(changed)
}

/// Scroll the open icon picker's list. The picker loads up to 120 local
/// and remote icons — far more than fit — so the list must scroll; this
/// runs before `over_topmost_panel`, which would otherwise swallow the
/// event without advancing the rows.
pub fn scroll_icon_picker(
    state: &mut EditorState,
    panel_rect: Option<Rect>,
    point: Point2D,
    delta_y: f32,
) -> Option<bool> {
    if !state.editor_ui.icon_picker.open {
        return None;
    }
    let rect = panel_rect?;
    if !rect.contains(point) {
        return None;
    }
    use crate::widgets::icon_picker_panel::IconPickerPanel;
    let mut dirty = false;
    if let Some(panel) = IconPickerPanel::for_editor(state) {
        let max = panel.icon_picker_max_scroll(rect);
        let scroll = &mut state.editor_ui.icon_picker.scroll;
        let next = (scroll.offset - delta_y).clamp(0.0, max);
        if next != scroll.offset {
            scroll.offset = next;
            dirty = true;
        }
    }
    Some(dirty)
}

/// Scroll the Prompt Center card grid. The whole panel owns the wheel,
/// including its fixed header and empty padding, so canvas zoom/pan can
/// never fire through it.
pub fn scroll_prompt_center(
    state: &mut EditorState,
    panel_rect: Option<Rect>,
    point: Point2D,
    delta_y: f32,
) -> Option<bool> {
    if !state.editor_ui.prompt_center.open {
        return None;
    }
    let rect = panel_rect?;
    if !rect.contains(point) {
        return None;
    }
    let max = crate::widgets::PromptCenterPanel::for_editor(state)?.max_scroll(rect);
    let changed = scroll_by_max(&mut state.editor_ui.prompt_center.scroll, -delta_y, max);
    if changed {
        state.editor_ui.prompt_center.hover = None;
    }
    Some(changed)
}

/// Scroll the chat panel's *draft input* when the wheel lands over the
/// text area of a prompt too long to fit.
///
/// Swallows the event whenever the pointer is over the input, overflow or
/// not, so a wheel aimed at a one-line box can never zoom the canvas
/// underneath it. `chat_rect` is the panel rect the host laid out.
pub fn scroll_chat_input(
    state: &mut EditorState,
    chat_rect: Option<Rect>,
    now_ms: u64,
    point: Point2D,
    delta_y: f32,
) -> Option<bool> {
    use crate::widgets::AIChatPlaceholder;
    let chat_rect = chat_rect?;
    if state.chat.is_minimized() {
        return None;
    }
    let (input_rect, current, max) = {
        let panel = AIChatPlaceholder::from_editor_at(state, now_ms);
        let input_rect = panel.input_text_rect(chat_rect);
        let (current, max) = panel.input_scroll_state(chat_rect);
        (input_rect, current, max)
    };
    if !input_rect.contains(point) {
        return None;
    }
    if max <= 0.0 {
        return Some(false);
    }
    let next = (current - delta_y).clamp(0.0, max);
    Some(state.chat.set_input_scroll(next))
}

/// Scroll the chat transcript message list when a wheel / trackpad pan lands
/// over the panel body. The body swallows the event so a wheel over a long
/// reply never zooms the canvas beneath, and reaching the bottom re-pins
/// auto-follow.
pub fn scroll_chat_transcript(
    state: &mut EditorState,
    chat_rect: Option<Rect>,
    chat_panel_owner: u64,
    now_ms: u64,
    point: Point2D,
    delta_y: f32,
) -> Option<bool> {
    use crate::widgets::AIChatPlaceholder;
    if state.chat.messages.is_empty() {
        return None;
    }
    let chat_rect = chat_rect?;
    let (body, max) = {
        let panel = AIChatPlaceholder::from_editor_at(state, now_ms).owned_by(chat_panel_owner);
        (
            panel.body_rect(chat_rect),
            panel.transcript_scroll_max(chat_rect),
        )
    };
    if !body.contains(point) {
        return None;
    }
    let chat = &mut state.chat;
    if max <= 0.0 {
        if !chat.transcript_pinned || chat.transcript_scroll.offset != 0.0 {
            chat.transcript_pinned = true;
            chat.transcript_scroll.offset = 0.0;
            return Some(true);
        }
        return Some(false);
    }
    let cur = if chat.transcript_pinned {
        max
    } else {
        chat.transcript_scroll.offset.clamp(0.0, max)
    };
    let next = (cur - delta_y).clamp(0.0, max);
    let pinned = next >= max - 0.5;
    if (next - chat.transcript_scroll.offset).abs() > f32::EPSILON
        || chat.transcript_pinned != pinned
    {
        chat.transcript_scroll.offset = next;
        chat.transcript_pinned = pinned;
        return Some(true);
    }
    Some(false)
}

/// Scroll the open Typography font-family picker popup when the pointer lands
/// over it. Returns `None` when closed or outside the popup.
pub fn scroll_font_picker(
    state: &mut EditorState,
    panel: &crate::widgets::PropertyPanel,
    property_rect: Rect,
    point: Point2D,
    delta_y: f32,
) -> Option<bool> {
    if !state.editor_ui.font_picker.open || !panel.font_picker_contains(property_rect, point) {
        return None;
    }
    let max = panel.font_picker_max_scroll(property_rect);
    let ui = &mut state.editor_ui;
    let next = (ui.font_picker.scroll.offset - delta_y).clamp(0.0, max);
    if next != ui.font_picker.scroll.offset {
        ui.font_picker.scroll.offset = next;
        ui.font_picker.hover = None;
        ui.font_picker_import_hover = false;
        Some(true)
    } else {
        Some(false)
    }
}

/// Scroll the Agent-Settings embedded font picker popup when the pointer lands
/// over it. Returns `None` when outside `popup`.
pub fn scroll_settings_font_picker(
    state: &mut EditorState,
    popup: Rect,
    max_scroll: f32,
    point: Point2D,
    delta_y: f32,
) -> Option<bool> {
    if !popup.contains(point) {
        return None;
    }
    let ui = &mut state.editor_ui;
    let next = (ui.font_picker.scroll.offset - delta_y).clamp(0.0, max_scroll);
    if next != ui.font_picker.scroll.offset {
        ui.font_picker.scroll.offset = next;
        ui.font_picker.hover = None;
        ui.font_picker_import_hover = false;
        Some(true)
    } else {
        Some(false)
    }
}

/// Scroll the right-rail PropertyPanel body, giving open inspector popovers
/// (compositing picker, colour-variable picker, font picker) first refusal.
pub fn scroll_property_panel_with_popovers_2d(
    state: &mut EditorState,
    panel: &crate::widgets::PropertyPanel,
    property_rect: Rect,
    point: Point2D,
    delta_x: f32,
    delta_y: f32,
) -> Option<bool> {
    if state.editor_ui.compositing_picker.open
        && panel.compositing_picker_contains(property_rect, point)
    {
        return Some(false);
    }
    if let Some(dirty) = scroll_font_picker(state, panel, property_rect, point, delta_y) {
        return Some(dirty);
    }
    scroll_property_panel_body_2d(state, panel, property_rect, point, delta_x, delta_y)
}

/// Scroll the right-rail PropertyPanel body once the hosts' own
/// popover-priority preamble has declined the event: the Code tab's
/// horizontal framework strip, the Code preview box, then the panel's
/// own vertical scroll. `None` when the pointer is outside the rail.
pub fn scroll_property_panel_body(
    state: &mut EditorState,
    panel: &crate::widgets::PropertyPanel,
    property_rect: Rect,
    point: Point2D,
    delta_y: f32,
) -> Option<bool> {
    scroll_property_panel_body_2d(state, panel, property_rect, point, 0.0, delta_y)
}

/// Two-axis counterpart used by trackpad and one-finger pan paths. Only the
/// Code tab's framework strip consumes `delta_x`; the rest of the inspector
/// keeps its established vertical `delta_y` behaviour.
pub fn scroll_property_panel_body_2d(
    state: &mut EditorState,
    panel: &crate::widgets::PropertyPanel,
    property_rect: Rect,
    point: Point2D,
    delta_x: f32,
    delta_y: f32,
) -> Option<bool> {
    use crate::widgets::property_panel_code;
    if !property_rect.contains(point) {
        return None;
    }
    if matches!(
        state.editor_ui.effective_property_tab(),
        op_editor_core::PropertyTab::Code
    ) {
        let logical_rect = panel.logical_rect(property_rect);
        let logical_point = panel.logical_point(property_rect, point);
        // Code tab: a wheel over the framework strip scrolls it
        // horizontally (it's a single row), not the panel vertically.
        let touch_controls = state.editor_ui.touch_chrome();
        let (band_top, band_bottom) =
            property_panel_code::framework_row_band_for(logical_rect.origin.y, touch_controls);
        if logical_point.y >= band_top && logical_point.y <= band_bottom {
            let max = panel.physical_length(property_panel_code::framework_row_overflow_for(
                logical_rect.size.x,
                touch_controls,
            ));
            let strip_delta = if delta_x != 0.0 { delta_x } else { delta_y };
            let cg = &mut state.codegen;
            return Some(scroll_by_max(&mut cg.framework_scroll, -strip_delta, max));
        }
        let mut logical_codegen = state.codegen.clone();
        logical_codegen.framework_scroll.offset =
            panel.logical_length(logical_codegen.framework_scroll.offset);
        logical_codegen.code_scroll.offset =
            panel.logical_length(logical_codegen.code_scroll.offset);
        if property_panel_code::code_preview_rect(logical_rect, &logical_codegen)
            .is_some_and(|rect| rect.contains(logical_point))
        {
            let max = panel.physical_length(
                property_panel_code::code_preview_max_scroll(logical_rect, &logical_codegen)
                    .unwrap_or(0.0),
            );
            let cg = &mut state.codegen;
            return Some(scroll_by_max(&mut cg.code_scroll, -delta_y, max));
        }
    }
    // A wheel over the open colour-variable popup scrolls ITS list,
    // not the inspector behind it.
    if panel.color_variable_picker_contains(property_rect, point) {
        let max = panel.color_variable_picker_max_scroll(property_rect);
        let scroll = &mut state.editor_ui.property_color_variable_picker_scroll;
        return Some(scroll_by_max(scroll, -delta_y, max));
    }
    let max = (panel.content_height(property_rect) - property_rect.size.y).max(0.0);
    Some(scroll_by_max(
        &mut state.editor_ui.property_panel_scroll,
        -delta_y,
        max,
    ))
}

/// Scroll the layer rail: the Layers region below `layers_rows_top`,
/// the Pages region above it, each on both axes.
pub fn scroll_layer_panel(
    state: &mut EditorState,
    panel: &LayerPanel,
    rect: Rect,
    point: Point2D,
    delta_x: f32,
    delta_y: f32,
) -> Option<bool> {
    if !layer_panel_surface_open(state) {
        return None;
    }
    if !rect.contains(point) {
        return None;
    }
    let r = panel.regions(rect);
    let mut changed = false;
    let (vertical, horizontal, max_v, max_h) = if point.y >= r.layers_rows_top {
        (
            &mut state.editor_ui.layer_layers_scroll,
            &mut state.editor_ui.layer_layers_h_scroll,
            r.layers.max_offset,
            r.layers.max_horizontal_offset,
        )
    } else {
        (
            &mut state.editor_ui.layer_pages_scroll,
            &mut state.editor_ui.layer_pages_h_scroll,
            r.pages.max_offset,
            r.pages.max_horizontal_offset,
        )
    };
    if delta_y != 0.0 && scroll_by_max(vertical, -delta_y, max_v) {
        changed = true;
    }
    if delta_x != 0.0 && scroll_by_max(horizontal, -delta_x, max_h) {
        changed = true;
    }
    Some(changed)
}

/// Scroll the layer rail so the selection anchor's row is visible.
/// Returns whether the offset moved.
///
/// Expands all ancestors of the selected node to reveal its position
/// in the collapsed layer tree, then scrolls to bring the row into view.
/// Both operations happen in a single frame — if ancestors were collapsed,
/// the selected node's row is rebuilt and scroll offset is computed against
/// the post-expansion collapsed set.
pub fn reveal_layer_panel_selection(
    state: &mut EditorState,
    panel: &LayerPanel,
    rect: Rect,
) -> bool {
    if !layer_panel_surface_open(state) {
        return false;
    }
    let selected = state.selection.anchor.clone();
    if !selected.is_real() {
        return false;
    }

    // Expand all ancestors of the selected node to reveal it in the tree.
    let expanded = state.expand_layer_ancestors(&selected);

    // If ancestors were expanded, rebuild the items list to reflect the new
    // collapsed state, then compute the row index against the fresh items.
    let items = if expanded {
        // Rebuild items against the post-expansion collapsed set.
        rebuild_layer_items_for_reveal(state, panel)
    } else {
        // Ancestors were already expanded; use the existing cached items.
        (*panel.items).clone()
    };

    // Find the row index of the selected node in the (possibly rebuilt) items.
    let Some(index) = items.iter().position(|item| item.node_id == selected) else {
        return false;
    };

    // Compute the scroll offset that brings this row into view.
    let r = panel.regions(rect);
    if r.layers_view_h <= 0.0 {
        return false;
    }

    // After rebuilding items, recompute max_offset from the fresh item count.
    // The old r.layers.max_offset comes from the pre-expansion panel, so it
    // would clamp the scroll offset too tightly in scenarios where expansion
    // adds many rows (e.g., many collapsed nodes -> select deep node -> expand).
    let content_height = items.len() as f32 * panel.metrics.layer_row_height;
    let fresh_max_offset = (content_height - r.layers_view_h).max(0.0);

    let row_top = index as f32 * panel.metrics.layer_row_height;
    let row_bottom = row_top + panel.metrics.layer_row_height;
    let view_top = r.layers.offset;
    let view_bottom = view_top + r.layers_view_h;
    let next = if row_top < view_top {
        row_top
    } else if row_bottom > view_bottom {
        row_bottom - r.layers_view_h
    } else {
        view_top
    };
    let next = next.clamp(0.0, fresh_max_offset);

    // Record that we revealed this anchor, so we don't re-expand on the
    // next frame if the user manually re-collapses an ancestor.
    state.editor_ui.last_revealed_layer_anchor = Some(selected);

    // Update the scroll offset if it changed and return whether we made changes.
    let scroll = &mut state.editor_ui.layer_layers_scroll;
    if (scroll.offset - next).abs() > f32::EPSILON {
        scroll.offset = next;
        true
    } else {
        // Scroll offset didn't change, but we still expanded ancestors and
        // recorded the anchor, so return false to indicate no scroll update.
        false
    }
}

/// Rebuild the layer items list against the current collapsed state.
/// Used by reveal_layer_panel_selection to recompute items after expanding
/// ancestors, so the selected node's row exists in the rebuilt list.
fn rebuild_layer_items_for_reveal(
    state: &EditorState,
    _panel: &LayerPanel,
) -> Vec<crate::widgets::layer_panel::LayerItem> {
    let rename = RenameView::from_state(state);
    let cx = WalkCx::from_state(state);
    let mut items = Vec::new();
    for child in state.active_children() {
        walk(child, &cx, 0, &mut items);
    }
    apply_layer_rename(&mut items, &rename);
    items
}

fn layer_panel_surface_open(state: &EditorState) -> bool {
    state.editor_ui.sidebar_open
        || (state.editor_ui.touch_chrome()
            && state.editor_ui.mobile_sheet == Some(MobileSheetKind::Layers))
}

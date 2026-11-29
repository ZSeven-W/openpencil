//! Pure free-function host input/paint/drag flows shared by `op-host-native`
//! and `op-host-web` (`widget_host`).
//!
//! Unlike trait-based bridges, these free functions take `&mut EditorState` and
//! small value parameters directly, eliminating duplicated host wrapper blocks
//! without adding trait-impl boilerplate on either host.

use op_editor_core::chat::ChatTranscriptSelection;
use op_editor_core::codegen::CodeSelection;
use op_editor_core::host_drag_transitions as core_drag;
use op_editor_core::host_keyboard_transitions as kb_shared;
use op_editor_core::{ButtonPressTarget, EditorState, NodeId, Tool};

use super::chat_click_flow::{self, ChatClickStep, ChatHostAction};
use super::chrome_menu_flow::{self, ExportQuickMenuOutcome, FigmaImportPressOutcome};
use super::drag_flow::{self, CanvasPressResolution};
use super::editor_state_ext;
use super::floating_panel_hover_flow::{
    probe_chat_model_picker_overlay, ChatModelPickerOverlayProbe,
};
use super::press_flow::{self, TopBarPress};
use super::property_panel_code;
use super::scroll_flow;
use super::{
    AIChatHit, AIChatPlaceholder, ChatResizeEdge, DropPosition, LayerPanel, PropertyPanel,
    PropertyPanelAction, SelectionHandle, TopBarHit,
};
use crate::layout_scene::LayoutScene;
use crate::util::resize_bounds;
use crate::{Point2D, Rect};

/// Build and auto-reveal the left-rail [`LayerPanel`] for paint, honoring an
/// active drag-to-reorder source if present.
pub fn prepare_layer_panel_for_paint(
    state: &mut EditorState,
    scene: &LayoutScene,
    layer_panel_rect: Rect,
    drag: Option<(&NodeId, bool, f32, f32)>,
    cached_panel: impl Fn(&EditorState) -> LayerPanel,
) -> LayerPanel {
    let active_drag = drag.filter(|(source, active, _, _)| {
        *active
            && scene
                .active_page()
                .is_some_and(|p| p.find(source.as_str()).is_some())
    });
    let mut panel = if let Some((source, _, _, _)) = active_drag {
        LayerPanel::from_editor_with_drag_source(state, source)
    } else {
        cached_panel(state)
    };
    if active_drag.is_none() {
        let should_reveal = match (
            &state.selection.anchor,
            &state.editor_ui.last_revealed_layer_anchor,
        ) {
            (anchor, last) if anchor.is_real() => Some(anchor) != last.as_ref(),
            _ => false,
        };
        if should_reveal {
            scroll_flow::reveal_layer_panel_selection(state, &panel, layer_panel_rect);
            panel = cached_panel(state);
        }
    }
    if let Some((source, _, cx, cy)) = active_drag {
        panel.drop_target = panel.drop_target_at(layer_panel_rect, Point2D::new(cx, cy));
        if let Some(item) = LayerPanel::ghost_item_for(state, source) {
            panel.drag_ghost = Some((item, cy));
        }
    }
    panel
}

/// Start a Codegen panel code-text selection press at character `anchor`.
pub fn begin_code_selection_press(state: &mut EditorState, anchor: usize) {
    state.codegen.code_selection = Some(CodeSelection {
        anchor,
        focus: anchor,
    });
    state.chat.transcript_selection = None;
    state.codegen.framework_hover = None;
    state.codegen.action_hover = None;
    state.chat.focused = false;
}

/// Record the pressed visual target for a PropertyPanel action hit.
pub fn set_property_action_pressed_button(
    state: &mut EditorState,
    panel: &PropertyPanel,
    property_rect: Rect,
    point: Point2D,
    action: &PropertyPanelAction,
) {
    state.editor_ui.pressed_button = if let PropertyPanelAction::Codegen(codegen_action) = *action {
        property_panel_code::codegen_hover_for_action(codegen_action)
            .map(ButtonPressTarget::Codegen)
    } else {
        panel
            .action_hover_index(property_rect, point)
            .map(ButtonPressTarget::PropertyPanel)
    };
}

/// Shared TopBar press prologue: blur collab join caret, record pressed visual
/// target, and run [`press_flow::apply_shared_top_bar_hit`].
pub fn apply_top_bar_press_shared(
    state: &mut EditorState,
    hit: TopBarHit,
    now_ms: u64,
) -> TopBarPress {
    state.editor_ui.blur_collab_join_input();
    let pressed = editor_state_ext::topbar_button_hover(hit);
    state.editor_ui.pressed_button = Some(ButtonPressTarget::TopBar(pressed));
    press_flow::apply_shared_top_bar_hit(state, hit, now_ms)
}

/// Outcome of a press inside the AI chat panel's chrome/text surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChatSurfacePressOutcome {
    ConsumedDirty,
    StartResize(ChatResizeEdge),
    StartInputSelection(usize),
    StartTranscriptSelection {
        message_index: usize,
        anchor: usize,
    },
    StartDrag {
        grab_dx: f32,
        grab_dy: f32,
        pos_x: f32,
        pos_y: f32,
    },
    ForwardClick,
}

/// Classify and apply the shared state updates for an [`AIChatHit`] press.
pub fn apply_chat_surface_press(
    state: &mut EditorState,
    hit: AIChatHit,
    chat_rect: Rect,
    x: f32,
    y: f32,
    now_ms: u64,
    allow_resize: bool,
) -> ChatSurfacePressOutcome {
    let pinned = state.editor_ui.chat_pinned();
    match hit {
        AIChatHit::Resize(edge) => {
            if !allow_resize || pinned {
                return ChatSurfacePressOutcome::ConsumedDirty;
            }
            state.chat.focused = false;
            ChatSurfacePressOutcome::StartResize(edge)
        }
        AIChatHit::SelectInputText(anchor) => {
            chat_click_flow::begin_chat_input_selection(state, anchor, now_ms);
            ChatSurfacePressOutcome::StartInputSelection(anchor)
        }
        AIChatHit::SelectTranscriptText(message_index, anchor) => {
            chat_click_flow::begin_chat_transcript_selection(state, message_index, anchor);
            ChatSurfacePressOutcome::StartTranscriptSelection {
                message_index,
                anchor,
            }
        }
        AIChatHit::DragHandle => {
            if pinned {
                return ChatSurfacePressOutcome::ConsumedDirty;
            }
            state.chat.focused = false;
            ChatSurfacePressOutcome::StartDrag {
                grab_dx: x - chat_rect.origin.x,
                grab_dy: y - chat_rect.origin.y,
                pos_x: chat_rect.origin.x,
                pos_y: chat_rect.origin.y,
            }
        }
        _ => ChatSurfacePressOutcome::ForwardClick,
    }
}

/// Probe and apply the shared chat model-picker overlay press.
pub fn probe_model_picker_press(
    state: &mut EditorState,
    chat_rect: Option<Rect>,
    point: Point2D,
) -> ChatModelPickerOverlayProbe {
    probe_chat_model_picker_overlay(state, chat_rect, point)
}

/// Outcome flags from running the shared AI-chat click step.
#[derive(Debug, Default)]
pub struct ChatClickOutcome {
    pub handled: Option<bool>,
    pub host_action: Option<ChatHostAction>,
    pub dirty: bool,
    pub blank_press: bool,
    pub rotate_owner: bool,
    pub clear_picker_hover: bool,
}

/// Apply the shared [`ChatClickStep`] branches and return compact flags plus
/// any host-specific [`ChatHostAction`].
pub fn run_chat_click_step(
    state: &mut EditorState,
    hit: AIChatHit,
    now_ms: u64,
) -> ChatClickOutcome {
    let mut out = ChatClickOutcome::default();
    match chat_click_flow::apply_chat_hit(state, hit, now_ms) {
        ChatClickStep::Unhandled => out.handled = Some(false),
        ChatClickStep::Clean => out.handled = Some(true),
        ChatClickStep::Dirty => {
            out.dirty = true;
            out.handled = Some(true);
        }
        ChatClickStep::BlankPress => {
            out.blank_press = true;
            out.dirty = true;
            out.handled = Some(true);
        }
        ChatClickStep::RotateChatOwner => {
            out.rotate_owner = true;
            out.dirty = true;
            out.handled = Some(true);
        }
        ChatClickStep::ModelPickerToggled { opening } => {
            out.clear_picker_hover = opening;
            out.dirty = true;
            out.handled = Some(true);
        }
        ChatClickStep::Host(action) => out.host_action = Some(action),
    }
    out
}

/// True when any right-rail PropertyPanel popover or picker is open.
pub fn any_property_popover_open(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    ui.fill_type_picker.open
        || ui.export_scale_picker_open
        || ui.export_format_picker_open
        || ui.compositing_picker.open
        || ui.effect_add_picker_open
        || ui.interaction_menu_open
        || ui.padding_mode_popover_open
        || ui.stroke_mode_popover_open
        || ui.font_weight_picker_open
        || ui.font_picker.open
        || ui.property_color_variable_picker_open.is_some()
        || ui.image_fill_popover_open
        || ui.image_panel.search_open
        || ui.image_panel.generate_open
}

/// Drain all transient pointer-pressed visual states on pointer release.
/// Returns `(any_released, deferred_button, deferred_tracked_picker)`.
pub fn take_pressed_feedback(
    state: &mut EditorState,
) -> (bool, Option<ButtonPressTarget>, Option<usize>) {
    let ui = &mut state.editor_ui;
    let home = ui.home.pressed.take().is_some();
    let button = ui.pressed_button.take();
    let tracked = ui.git_panel.tracked_picker.pressed.take();
    let icon = ui.icon_picker.pressed.take().is_some();
    let released = home || button.is_some() || tracked.is_some() || icon;
    (released, button, tracked)
}

/// Shared TopBar press router: handles every host-identical TopBar hit and
/// returns `Err(platform_hit)` only for platform-specific arms.
pub fn route_top_bar_press_shared(
    state: &mut EditorState,
    hit: TopBarHit,
    now_ms: u64,
) -> Result<TopBarPress, TopBarHit> {
    let step = apply_top_bar_press_shared(state, hit, now_ms);
    if !matches!(step, TopBarPress::Platform) {
        return Ok(step);
    }
    match hit {
        TopBarHit::ToggleSidebar
        | TopBarHit::ToggleTheme
        | TopBarHit::ToggleLocale
        | TopBarHit::OpenAgentSettings
        | TopBarHit::Collaboration
        | TopBarHit::ToggleFileMenu
        | TopBarHit::OpenExportMenu
        | TopBarHit::OpenAssetCenter
        | TopBarHit::OpenImportMenu
        | TopBarHit::Home => Ok(TopBarPress::Handled),
        other => Err(other),
    }
}

/// Activate a node drag gesture using the optional collab ID allocator or local
/// counter, translating by `(total_dx, total_dy)` on initial threshold crossing.
pub fn activate_node_drag_shared(
    state: &mut EditorState,
    allocator: Option<&mut op_editor_core::DocumentIdAllocator>,
    next_node_id: &mut u64,
    alt_held: bool,
    total_dx: f64,
    total_dy: f64,
) -> Result<core_drag::NodeDragActivation, op_editor_core::id_allocator::IdAllocError> {
    if let Some(allocator) = allocator {
        core_drag::activate_node_drag_with_allocator(state, allocator, alt_held, total_dx, total_dy)
    } else {
        Ok(core_drag::activate_node_drag(
            state,
            next_node_id,
            alt_held,
            total_dx,
            total_dy,
        ))
    }
}

/// Group the current selection with optional collab ID allocator and history
/// snapshot. Returns `Ok(true)` when a group was created.
pub fn group_selected_with_history_shared(
    state: &mut EditorState,
    allocator: Option<&mut op_editor_core::DocumentIdAllocator>,
    next_node_id: &mut u64,
) -> Result<bool, op_editor_core::id_allocator::IdAllocError> {
    let snap = state.snapshot_for_history();
    let result = if let Some(allocator) = allocator {
        state.group_selected_with_allocator(allocator)
    } else {
        Ok(state.group_selected(next_node_id))
    };
    let grouped = result?.is_some();
    if grouped {
        state.history_push_past(snap);
    }
    Ok(grouped)
}

/// Compute `(bounds, bounds_moved)` for the live generation workspace refit
/// detector.
pub fn check_workspace_bounds_moved(
    state: &EditorState,
    scene: &LayoutScene,
    generating: bool,
) -> (Option<(f32, f32, f32, f32)>, bool) {
    let bounds = generating
        .then(|| scene.content_bounds())
        .flatten()
        .map(|c| (c.origin.x, c.origin.y, c.size.x, c.size.y));
    let moved = match (bounds, state.editor_ui.workspace.fitted_bounds) {
        (Some(now), Some(then)) => {
            (now.0 - then.0).abs() > 1.0
                || (now.1 - then.1).abs() > 1.0
                || (now.2 - then.2).abs() > 1.0
                || (now.3 - then.3).abs() > 1.0
        }
        (Some(_), None) => true,
        _ => false,
    };
    (bounds, moved)
}

/// Resolve the drop target for an active layer drag release; returns
/// `Some((source, position, anchor))` when a non-self reorder should commit.
pub fn resolve_layer_drag_drop(
    state: &EditorState,
    scene: &LayoutScene,
    source: &NodeId,
    layer_rect: Rect,
    cursor: Point2D,
) -> Option<(NodeId, DropPosition, NodeId)> {
    if scene
        .active_page()
        .is_none_or(|p| p.find(source.as_str()).is_none())
    {
        return None;
    }
    let panel = LayerPanel::from_editor_with_drag_source(state, source);
    let drop = panel.drop_target_at(layer_rect, cursor)?;
    if drop.anchor == *source {
        return None;
    }
    Some((source.clone(), drop.position, drop.anchor))
}

/// Shared canvas press resolution once image-crop entry/pan checks have run.
#[allow(clippy::too_many_arguments)]
pub fn resolve_canvas_node_press_core(
    state: &mut EditorState,
    hit_path: &[NodeId],
    now_ms: u64,
    shift_held: bool,
    text_edit_was_active: bool,
    mut on_crop_hit: impl FnMut(&mut EditorState, &NodeId) -> bool,
    mut on_exit_crop: impl FnMut(&mut EditorState),
    mut on_enter_crop: impl FnMut(&mut EditorState) -> bool,
) -> Option<CanvasPressResolution> {
    let resolved = core_drag::resolve_canvas_press(state, hit_path, now_ms, shift_held)?;
    if let Some(editing) = state.editor_ui.image_crop_editing.clone() {
        if hit_path.contains(&editing) && on_crop_hit(state, &editing) {
            return None;
        }
        on_exit_crop(state);
    }
    if resolved.is_double
        && !text_edit_was_active
        && resolved.selected_crop_is_deepest
        && on_enter_crop(state)
    {
        return None;
    }
    Some(drag_flow::resolve_canvas_press_action(
        state,
        resolved,
        hit_path,
        text_edit_was_active,
        shift_held,
        now_ms,
    ))
}

/// Apply one selection-handle resize drag move in screen coordinates.
#[allow(clippy::too_many_arguments)]
pub fn apply_selection_handle_resize_move(
    state: &mut EditorState,
    handle: SelectionHandle,
    start_screen_x: f32,
    start_screen_y: f32,
    start_bounds: Rect,
    start_authored_x: Option<f64>,
    start_authored_y: Option<f64>,
    x: f32,
    y: f32,
) {
    let zoom = state.viewport.zoom.max(0.0001);
    let dx = (x - start_screen_x) / zoom;
    let dy = (y - start_screen_y) / zoom;
    let new_bounds = resize_bounds(start_bounds, handle, dx, dy);
    let new_x = handle.moves_left_edge().then(|| {
        start_authored_x.unwrap_or(0.0) + f64::from(new_bounds.origin.x - start_bounds.origin.x)
    });
    let new_y = handle.moves_top_edge().then(|| {
        start_authored_y.unwrap_or(0.0) + f64::from(new_bounds.origin.y - start_bounds.origin.y)
    });
    state.resize_selected_bounds(
        op_editor_core::DocRect {
            x: new_bounds.origin.x as f64,
            y: new_bounds.origin.y as f64,
            w: new_bounds.size.x as f64,
            h: new_bounds.size.y as f64,
        },
        handle.resize_axes(),
        new_x,
        new_y,
    );
}

/// Update code, chat-input, or chat-transcript drag selection focus.
pub fn apply_code_selection_drag_focus(
    state: &mut EditorState,
    anchor: usize,
    focus: Option<usize>,
) -> bool {
    let Some(focus) = focus else {
        return false;
    };
    let next = Some(CodeSelection { anchor, focus });
    if state.codegen.code_selection != next {
        state.codegen.code_selection = next;
        return true;
    }
    false
}

pub fn apply_chat_input_drag_focus(
    state: &mut EditorState,
    anchor: usize,
    focus: Option<usize>,
    now_ms: u64,
) -> bool {
    let Some(focus) = focus else {
        return false;
    };
    if state.chat.drag_input_selection(anchor, focus, now_ms) {
        state.chat.focused = true;
        return true;
    }
    false
}

pub fn apply_chat_transcript_drag_focus(
    state: &mut EditorState,
    drag_message_index: usize,
    anchor: usize,
    hit: Option<(usize, usize)>,
) -> bool {
    let Some((message_index, focus)) = hit else {
        return false;
    };
    if message_index != drag_message_index {
        return false;
    }
    let next = Some(ChatTranscriptSelection {
        message_index,
        anchor,
        focus,
    });
    if state.chat.transcript_selection != next {
        state.chat.transcript_selection = next;
        return true;
    }
    false
}

/// Probe the character offset inside the AI chat input or transcript at `(x, y)`.
pub fn probe_chat_input_offset(
    state: &EditorState,
    chat_rect: Rect,
    owner: u64,
    now_ms: u64,
    point: Point2D,
) -> Option<usize> {
    match AIChatPlaceholder::from_editor_at(state, now_ms)
        .owned_by(owner)
        .hit_test(chat_rect, point)
    {
        Some(AIChatHit::SelectInputText(offset)) => Some(offset),
        _ => None,
    }
}

pub fn probe_chat_transcript_offset(
    state: &EditorState,
    chat_rect: Rect,
    owner: u64,
    now_ms: u64,
    point: Point2D,
) -> Option<(usize, usize)> {
    match AIChatPlaceholder::from_editor_at(state, now_ms)
        .owned_by(owner)
        .hit_test(chat_rect, point)
    {
        Some(AIChatHit::SelectTranscriptText(message_index, offset)) => {
            Some((message_index, offset))
        }
        _ => None,
    }
}

/// Dispatch Export Quick-Menu press; returns `(needs_blur, dirty)`.
pub fn dispatch_export_quick_menu_press_shared(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> (bool, bool) {
    match chrome_menu_flow::press_export_quick_menu(state, panel_rect, point) {
        ExportQuickMenuOutcome::Swallow => (false, false),
        ExportQuickMenuOutcome::Applied => (false, true),
        ExportQuickMenuOutcome::ClosedOutside => (true, true),
    }
}

/// Dispatch Figma Import Modal press; returns `needs_blur`.
pub fn dispatch_figma_import_press_shared(
    state: &mut EditorState,
    point: Point2D,
    viewport_w: f32,
    viewport_h: f32,
) -> bool {
    match chrome_menu_flow::press_figma_import_modal(state, point, viewport_w, viewport_h) {
        FigmaImportPressOutcome::Closed => false,
        FigmaImportPressOutcome::ClosedOutside | FigmaImportPressOutcome::BlurInside => true,
        FigmaImportPressOutcome::QueueAction(action) => {
            chrome_menu_flow::apply_figma_import_action(state, action);
            false
        }
    }
}

/// Resolve a bare-letter editor tool shortcut key.
pub fn bare_tool_for_key(key: &str) -> Option<Tool> {
    match key.to_ascii_lowercase().as_str() {
        "v" => Some(Tool::Select),
        "r" => Some(Tool::Rect),
        "o" => Some(Tool::Ellipse),
        "l" => Some(Tool::Line),
        "t" => Some(Tool::Text),
        "f" => Some(Tool::Frame),
        "p" => Some(Tool::Pen),
        "y" => Some(Tool::Polygon),
        "h" => Some(Tool::Hand),
        _ => None,
    }
}

/// Shared copy handler when no higher text input owns the keyboard.
pub fn apply_copy_selection_shared(state: &mut EditorState, input_active: bool) -> bool {
    if state.chat.focused {
        if let Some(text) = state.chat.selected_input_text().map(str::to_string) {
            state.chat.queue_copy_text(text);
            return true;
        }
        return false;
    }
    if input_active {
        return false;
    }
    if let Some(text) = state.codegen.selected_code_text() {
        state.chat.queue_copy_text(text.to_string());
        return true;
    }
    if let Some(text) = state.chat.selected_transcript_text().map(str::to_string) {
        state.chat.queue_copy_text(text);
        return true;
    }
    state.copy_selected()
}

/// Compute the device-frame content clip rect and scrolled content origin.
pub fn device_frame_content_clip_and_origin(
    frame_rect: Rect,
    content_origin: Point2D,
    fit: f32,
    scroll_y: f32,
    top_inset: f32,
    bottom_inset: f32,
) -> (Rect, Point2D) {
    let clip = Rect {
        origin: Point2D::new(frame_rect.origin.x, frame_rect.origin.y + top_inset),
        size: Point2D::new(
            frame_rect.size.x,
            frame_rect.size.y - top_inset - bottom_inset,
        ),
    };
    let origin = Point2D::new(content_origin.x, content_origin.y - scroll_y * fit);
    (clip, origin)
}

/// Apply the shared deferred `ImageProviderOption` mutation on pointer release.
pub fn apply_deferred_image_provider_option(
    state: &mut EditorState,
    index: usize,
    provider: op_editor_core::agent_settings::ImageGenProvider,
    take_over_browser: bool,
) {
    let settings = &mut state.editor_ui.agent_settings;
    if take_over_browser {
        settings.take_over_browser_image_profile(index);
    }
    if let Some(profile) = settings.image_gen_profiles.get_mut(index) {
        if profile.provider != provider {
            profile.provider = provider;
            profile.model.clear();
        }
    }
    settings.image_gen_provider_menu_open = None;
}

/// Apply shared rename/text/variables/property text character input; returns
/// `Some(changed)` when one of these surfaces claimed `c`.
pub fn apply_common_text_char(state: &mut EditorState, c: char, now_ms: u64) -> Option<bool> {
    if let Some(changed) = kb_shared::text_edit_text(state, c, now_ms) {
        return Some(changed);
    }
    if kb_shared::variables_search_text(state, c, now_ms) {
        return Some(true);
    }
    if kb_shared::variables_header_text(state, c, now_ms) {
        return Some(true);
    }
    if op_editor_core::host_preset_name_draft::preset_name_text(state, c, now_ms) {
        return Some(true);
    }
    if let Some(changed) = kb_shared::variable_row_text(state, c, now_ms) {
        return Some(changed);
    }
    if let Some(changed) = kb_shared::property_input_text(state, c, now_ms) {
        return Some(changed);
    }
    None
}

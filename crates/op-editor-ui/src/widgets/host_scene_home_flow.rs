//! Shared host flow helpers consolidating duplicated canvas-drag, chat,
//! property color-picker, preview device-frame, Studio Home, workspace, and
//! rail-paint logic between `op-host-native` and `op-host-web`.

use op_editor_core::agent_settings::ImageGenField;
use op_editor_core::host_drag_state::{
    ChatDragState, ChatInputSelectionDragState, ChatTextSelectionDragState, CodeSelectionDragState,
};
use op_editor_core::host_drag_transitions as core_drag;
use op_editor_core::id_allocator::IdAllocError;
use op_editor_core::ui_draft::ColorTarget;
use op_editor_core::{
    AgentSettingsButton, ButtonPressTarget, DocumentIdAllocator, EditorState, FileAction, NodeId,
    PreviewDeviceKind,
};

use crate::layout_scene::LayoutScene;
use crate::widgets::chat_click_flow::ChatHostAction;
use crate::widgets::drag_flow::{self, CanvasPressResolution};
use crate::widgets::file_ingest_flow;
use crate::widgets::host_frame_bookkeeping as bookkeeping;
use crate::widgets::host_input_flow::{
    self, apply_chat_surface_press, prepare_layer_panel_for_paint, run_chat_click_step,
    ChatSurfacePressOutcome,
};
use crate::widgets::host_keyboard_flow::{self, EnterFocusCommit};
use crate::widgets::host_scroll_slides_bridge::OverlayPickerHostSurface;
use crate::widgets::host_surface_bridge::{
    EditorHostSurface, ImageCropHostExt, ImageCropHostSurface,
};
use crate::widgets::missing_fonts_flow;
use crate::widgets::property_panel_dispatch;
use crate::widgets::studio_home_flow::HomeHitFollowup;
use crate::widgets::{
    AIChatHit, CanvasLayoutTransition, ChatResizeEdge, FontWeightChoice, LayerPanel, PaintCx,
    PropertyPanel, PropertyPanelAction, ToolbarAction, Widget,
};
use crate::{Color, Point2D, Rect, RenderBackend};

/// Paint the left-rail `LayerPanel`, syncing drop-indicator geometry when a
/// layer drag is active.
#[allow(clippy::too_many_arguments)]
pub fn paint_layer_panel_shared(
    backend: &mut dyn RenderBackend,
    state: &mut EditorState,
    scene: &LayoutScene,
    rect: Rect,
    layer_owner: u64,
    now_ms: u64,
    drag_info: Option<(&NodeId, bool, f32, f32)>,
) {
    let mut layer_panel = prepare_layer_panel_for_paint(state, scene, rect, drag_info, |s| {
        LayerPanel::from_editor_owned(s, layer_owner)
    });
    layer_panel.now_ms = now_ms;
    let mut cx = PaintCx { backend };
    layer_panel.paint(&mut cx, rect);
}

/// Apply the panel-toggle toolbar actions shared identically across hosts.
/// Returns `Some(true)` when handled, `None` for host-specific undo/redo.
pub fn apply_toolbar_panel_toggle(state: &mut EditorState, action: ToolbarAction) -> Option<bool> {
    match action {
        ToolbarAction::ToggleVariablesPanel => {
            state.editor_ui.toggle_variables_panel();
            Some(true)
        }
        ToolbarAction::ToggleDesignPanel => {
            state.editor_ui.toggle_design_md_panel();
            Some(true)
        }
        ToolbarAction::ToggleComments => {
            op_editor_core::comment_ui::toggle_comment_mode(state);
            Some(true)
        }
        ToolbarAction::Undo | ToolbarAction::Redo => None,
    }
}

/// Follow-up required by a host after [`route_chat_surface_press_with_drags`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatPressFollowup {
    ConsumedClean,
    ConsumedDirty,
    StartResize(ChatResizeEdge),
    ForwardClick,
}

/// Route a chat-panel surface press, populating the shared drag states directly.
#[allow(clippy::too_many_arguments)]
pub fn route_chat_surface_press_with_drags(
    state: &mut EditorState,
    hit: AIChatHit,
    chat_rect: Rect,
    x: f32,
    y: f32,
    now_ms: u64,
    allow_resize: bool,
    input_sel_drag: &mut Option<ChatInputSelectionDragState>,
    transcript_sel_drag: &mut Option<ChatTextSelectionDragState>,
    chat_drag: &mut Option<ChatDragState>,
) -> ChatPressFollowup {
    match apply_chat_surface_press(state, hit, chat_rect, x, y, now_ms, allow_resize) {
        ChatSurfacePressOutcome::ConsumedDirty => ChatPressFollowup::ConsumedClean,
        ChatSurfacePressOutcome::StartResize(edge) => ChatPressFollowup::StartResize(edge),
        ChatSurfacePressOutcome::StartInputSelection(anchor) => {
            *input_sel_drag = Some(ChatInputSelectionDragState { anchor });
            ChatPressFollowup::ConsumedDirty
        }
        ChatSurfacePressOutcome::StartTranscriptSelection {
            message_index,
            anchor,
        } => {
            *transcript_sel_drag = Some(ChatTextSelectionDragState {
                message_index,
                anchor,
            });
            ChatPressFollowup::ConsumedDirty
        }
        ChatSurfacePressOutcome::StartDrag {
            grab_dx,
            grab_dy,
            pos_x,
            pos_y,
        } => {
            *chat_drag = Some(ChatDragState {
                grab_dx,
                grab_dy,
                pos_x,
                pos_y,
            });
            ChatPressFollowup::ConsumedDirty
        }
        ChatSurfacePressOutcome::ForwardClick => ChatPressFollowup::ForwardClick,
    }
}

/// Result of [`HostInteractionExt::dispatch_chat_click_preamble_shared`]: either
/// already handled or a host-specific [`ChatHostAction`] to run.
pub enum ChatClickDispatch {
    Done(bool),
    HostAction(ChatHostAction),
}

/// Drag-threshold + doc-space delta check for the start of a node-drag move.
pub fn node_drag_threshold_and_delta(
    moved: bool,
    press_x: f32,
    press_y: f32,
    x: f32,
    y: f32,
    threshold_px: f32,
    zoom: f32,
) -> Option<(f32, f64, f64)> {
    if !moved && (x - press_x).abs() <= threshold_px && (y - press_y).abs() <= threshold_px {
        return None;
    }
    let z = zoom.max(0.0001);
    let total_dx = ((x - press_x) / z) as f64;
    let total_dy = ((y - press_y) / z) as f64;
    Some((z, total_dx, total_dy))
}

/// Run initial node-drag activation (including Option/Alt duplicate cloning),
/// storing duplicated source ids when applicable.
#[allow(clippy::too_many_arguments)]
pub fn activate_node_drag_into(
    state: &mut EditorState,
    collab_allocator: Option<&mut DocumentIdAllocator>,
    next_node_id: &mut u64,
    alt_held: bool,
    total_dx: f64,
    total_dy: f64,
    option_drag_source_ids: &mut Vec<NodeId>,
) -> Result<bool, IdAllocError> {
    let activation = host_input_flow::activate_node_drag_shared(
        state,
        collab_allocator,
        next_node_id,
        alt_held,
        total_dx,
        total_dy,
    )?;
    if activation.duplicated {
        *option_drag_source_ids = activation.option_drag_source_ids;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Check chat availability and expand the composer-only card into the chat tab
/// before sending a message. Returns `false` when no chat models are configured.
pub fn prepare_chat_composer_for_send(state: &mut EditorState) -> bool {
    if state.chat.available_models.is_empty() {
        return false;
    }
    if state.editor_ui.chat_composer_only() {
        state.editor_ui.enter_chat_tab();
    }
    true
}

/// Handle property-panel color-picker open actions directly on `EditorState`.
/// Returns `Ok(())` when the action opened a color picker, or `Err(action)`
/// for all other property actions.
pub fn try_apply_property_color_picker_action(
    state: &mut EditorState,
    action: PropertyPanelAction,
    click_y: f32,
) -> Result<(), PropertyPanelAction> {
    match action {
        PropertyPanelAction::OpenColorPicker(target) => {
            let _ = state.open_color_picker(property_panel_dispatch::color_target(target), click_y);
            Ok(())
        }
        PropertyPanelAction::OpenFillColorPicker(index) => {
            state.editor_ui.close_color_variable_picker();
            let _ = state.open_color_picker_for_fill(ColorTarget::Fill, index, click_y);
            Ok(())
        }
        PropertyPanelAction::OpenEffectColorPicker(index) => {
            let _ = state.open_color_picker(ColorTarget::EffectColor(index), click_y);
            Ok(())
        }
        other => Err(other),
    }
}

/// Toggle the Studio Home model picker chip, falling back to the connect card
/// when no usable chat agent is configured.
pub fn press_home_model_chip_shared(state: &mut EditorState, now_ms: u64) {
    if !state.has_usable_chat_agent() {
        state.editor_ui.home.connect_card_open = true;
        return;
    }
    if state.editor_ui.toggle_chat_model_picker() {
        state.editor_ui.close_parallel_agents_picker();
        state.editor_ui.chat_model_picker_input.touch(now_ms);
    }
}

/// Handle Studio Home hit followups that mutate only `EditorState`, returning
/// `None` when handled or `Some(followup)` for host-specific followups.
pub fn apply_home_common_followup(
    state: &mut EditorState,
    followup: HomeHitFollowup,
    now_ms: u64,
) -> Option<HomeHitFollowup> {
    match followup {
        HomeHitFollowup::Handled => None,
        HomeHitFollowup::Recent(index) => {
            if index < state.editor_ui.recent_files.len() {
                state.editor_ui.pending_file_action = Some(FileAction::OpenRecent(index));
            }
            None
        }
        HomeHitFollowup::ModelChip => {
            press_home_model_chip_shared(state, now_ms);
            None
        }
        HomeHitFollowup::NewCanvas => {
            state.editor_ui.pending_file_action = Some(FileAction::New);
            None
        }
        HomeHitFollowup::OpenFile => {
            state.editor_ui.pending_file_action = Some(FileAction::Open);
            None
        }
        other => Some(other),
    }
}

/// Compute the clamped next device-preview scroll offset and whether it moved.
pub fn compute_device_scroll_step(
    current_scroll_y: f32,
    screen_delta_y: f32,
    fit: f32,
    max_scroll: f32,
) -> (f32, bool) {
    let next = (current_scroll_y - screen_delta_y / fit).clamp(0.0, max_scroll);
    let moved = (next - current_scroll_y).abs() > f32::EPSILON;
    (next, moved)
}

/// Update `EditorState` and reset scroll/capture state when switching the
/// preview device switcher segment.
pub fn apply_preview_device_selection(
    state: &mut EditorState,
    manual_pick: &mut Option<PreviewDeviceKind>,
    scroll_y: &mut f32,
    kind: PreviewDeviceKind,
) {
    *manual_pick = Some(kind);
    state.editor_ui.preview.device = Some(kind);
    *scroll_y = 0.0;
}

/// Linearly interpolate two RGBA colors for the device-frame bezel blend.
pub fn lerp_preview_bezel_color(canvas_surface: Color, settled_fill: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: canvas_surface.r + (settled_fill.r - canvas_surface.r) * t,
        g: canvas_surface.g + (settled_fill.g - canvas_surface.g) * t,
        b: canvas_surface.b + (settled_fill.b - canvas_surface.b) * t,
        a: canvas_surface.a + (settled_fill.a - canvas_surface.a) * t,
    }
}

/// Host-specific side-effect callbacks invoked by [`HostInteractionExt`].
pub enum HostInteractionAction {
    ShowCollabIdError(IdAllocError),
    RefreshMissingFontsAfterDocChange,
    RotateChatOwner,
    ClearChatPickerHover,
    ApplyPropertyAction(PropertyPanelAction),
    FocusImageGenProfile(usize, ImageGenField),
    ScrollLayerSelection(f32, f32),
    StartNodeDrag(f32, f32),
    CommitVariablesHeader,
    CommitVariableRow,
    CommitEffectParam,
    QueueDraftRefine,
    ApplyWorkspaceFit(f32, f32),
    ClearLastHoverProbe,
    CommitNodeDragDrop(bool, f64, f64),
}

/// Outcome returned by [`HostInteractionExt::step_node_drag_activate_shared`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NodeDragStepActivation {
    BelowThreshold,
    CancelDrag,
    Ready {
        zoom: f32,
        total_dx: f64,
        total_dy: f64,
    },
}

/// Compact surface trait implemented by both `WidgetHostNative` and web
/// `WidgetHost` so multi-line shared host interactions collapse to 1-line calls.
pub trait HostInteractionSurface:
    EditorHostSurface + OverlayPickerHostSurface + ImageCropHostSurface
{
    fn ix_alloc_fields_mut(
        &mut self,
    ) -> (
        &mut EditorState,
        Option<&mut DocumentIdAllocator>,
        &mut u64,
        &mut Vec<NodeId>,
    );
    fn ix_layout_transition_mut(&mut self) -> &mut Option<CanvasLayoutTransition>;
    fn ix_code_selection_drag_mut(&mut self) -> &mut Option<CodeSelectionDragState>;
    /// Returns `(shift_held, alt_held, last_viewport_w, last_viewport_h)`.
    fn ix_flags(&self) -> (bool, bool, f32, f32);
    fn ix_on_action(&mut self, action: HostInteractionAction);
}

/// Blanket shared host interaction methods built atop [`HostInteractionSurface`].
pub trait HostInteractionExt: HostInteractionSurface {
    fn start_layout_transition_from_scene_shared(&mut self, before: LayoutScene) {
        self.host_refresh_layout_scene();
        let now_ms = self.host_now_ms();
        let transition = bookkeeping::transition_between(&before, self.host_layout_scene(), now_ms);
        *self.ix_layout_transition_mut() = transition;
    }

    fn start_layout_transition_from_scene_excluding_shared(
        &mut self,
        before: LayoutScene,
        excluded_id: &NodeId,
    ) {
        self.host_refresh_layout_scene();
        let now_ms = self.host_now_ms();
        let transition = bookkeeping::transition_between_excluding(
            &before,
            self.host_layout_scene(),
            now_ms,
            excluded_id,
        );
        *self.ix_layout_transition_mut() = transition;
    }

    fn start_layout_transition_from_bounds_shared(&mut self, node_id: &NodeId, bounds: Rect) {
        let now_ms = self.host_now_ms();
        *self.ix_layout_transition_mut() =
            bookkeeping::transition_from_single_bounds(node_id, bounds, now_ms);
    }

    fn paste_figma_nodes_shared(
        &mut self,
        nodes: &[jian_ops_schema::node::PenNode],
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let (state, mut collab_alloc, next_id, _) = self.ix_alloc_fields_mut();
        let pasted = file_ingest_flow::paste_figma_nodes_with(
            state,
            nodes,
            viewport_w,
            viewport_h,
            |n, t| {
                if let Some(allocator) = collab_alloc.as_deref_mut() {
                    op_editor_core::walkers::deep_clone_with_allocator(n, allocator, t)
                } else {
                    Ok(op_editor_core::walkers::deep_clone_with_new_ids(
                        n, next_id, t,
                    ))
                }
            },
        );
        match pasted {
            Ok(true) => {
                self.host_mark_dirty();
                self.ix_on_action(HostInteractionAction::RefreshMissingFontsAfterDocChange);
                true
            }
            Ok(false) => false,
            Err(error) => {
                self.ix_on_action(HostInteractionAction::ShowCollabIdError(error));
                true
            }
        }
    }

    fn step_node_drag_activate_shared(
        &mut self,
        x: f32,
        y: f32,
        drag_moved: bool,
        press_x: f32,
        press_y: f32,
        threshold_px: f32,
    ) -> NodeDragStepActivation {
        let zoom = self.host_editor_state().viewport.zoom;
        let Some((zoom, total_dx, total_dy)) =
            node_drag_threshold_and_delta(drag_moved, press_x, press_y, x, y, threshold_px, zoom)
        else {
            return NodeDragStepActivation::BelowThreshold;
        };
        if !drag_moved {
            let (_, alt_held, _, _) = self.ix_flags();
            *self.ix_layout_transition_mut() = None;
            let mutation = if alt_held {
                op_editor_core::CollabDocumentMutation::Unsupported(
                    op_editor_core::CollabUnsupportedFeature::Duplicate,
                )
            } else {
                op_editor_core::CollabDocumentMutation::NodeMove
            };
            if !self.picker_collab_allows_mutation(mutation) {
                return NodeDragStepActivation::CancelDrag;
            }
            let (state, collab_alloc, next_id, option_ids) = self.ix_alloc_fields_mut();
            match activate_node_drag_into(
                state,
                collab_alloc,
                next_id,
                alt_held,
                total_dx,
                total_dy,
                option_ids,
            ) {
                Ok(true) => {
                    self.host_invalidate_scene_cache();
                    self.host_mark_dirty();
                }
                Ok(false) => {}
                Err(error) => {
                    self.ix_on_action(HostInteractionAction::ShowCollabIdError(error));
                    return NodeDragStepActivation::CancelDrag;
                }
            }
        }
        NodeDragStepActivation::Ready {
            zoom,
            total_dx,
            total_dy,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_canvas_node_press_shared(
        &mut self,
        hit_path: &[NodeId],
        x: f32,
        y: f32,
        text_edit_was_active: bool,
        viewport_w: f32,
        viewport_h: f32,
        mark_dirty_on_select: bool,
    ) -> bool {
        let now_ms = self.host_now_ms();
        let (shift_held, _, _, _) = self.ix_flags();
        let Some(resolved) = core_drag::resolve_canvas_press(
            self.host_editor_state_mut(),
            hit_path,
            now_ms,
            shift_held,
        ) else {
            return false;
        };
        if let Some(editing) = self
            .host_editor_state()
            .editor_ui
            .image_crop_editing
            .clone()
        {
            if hit_path.contains(&editing)
                && self.start_active_image_crop_drag(&editing, hit_path, x, y)
            {
                return true;
            }
            self.exit_image_crop_edit();
        }
        if resolved.is_double
            && !text_edit_was_active
            && resolved.selected_crop_is_deepest
            && self.enter_selected_image_crop_edit()
        {
            return true;
        }
        match drag_flow::resolve_canvas_press_action(
            self.host_editor_state_mut(),
            resolved,
            hit_path,
            text_edit_was_active,
            shift_held,
            now_ms,
        ) {
            CanvasPressResolution::DeepestTextEdit | CanvasPressResolution::EnteredChildScope => {
                self.ix_on_action(HostInteractionAction::ClearLastHoverProbe);
                self.ix_on_action(HostInteractionAction::ScrollLayerSelection(
                    viewport_w, viewport_h,
                ));
                self.host_mark_dirty();
            }
            CanvasPressResolution::StartedPrimaryTextEdit => {
                self.host_mark_dirty();
            }
            CanvasPressResolution::Selected { should_start_drag } => {
                self.ix_on_action(HostInteractionAction::ScrollLayerSelection(
                    viewport_w, viewport_h,
                ));
                if should_start_drag {
                    self.ix_on_action(HostInteractionAction::StartNodeDrag(x, y));
                }
                if mark_dirty_on_select {
                    self.host_mark_dirty();
                }
            }
        }
        true
    }

    fn finish_node_drag_release_shared(
        &mut self,
        drag_moved: bool,
        total_dx: f64,
        total_dy: f64,
        overlay_bounds: Option<Rect>,
    ) {
        self.host_refresh_layout_scene();
        let before_scene = self.host_layout_scene().clone();
        let prep =
            drag_flow::prepare_node_drag_release(self.host_editor_state_mut(), overlay_bounds);
        if prep.should_commit_drop {
            self.ix_on_action(HostInteractionAction::CommitNodeDragDrop(
                drag_moved, total_dx, total_dy,
            ));
        }
        self.ix_alloc_fields_mut().3.clear();
        self.host_mark_dirty();
        if prep.should_commit_drop {
            self.start_layout_transition_from_scene_shared(before_scene);
        } else {
            self.host_refresh_layout_scene();
            if let Some((node_id, bounds)) = prep.release_overlay {
                self.start_layout_transition_from_bounds_shared(&node_id, bounds);
            }
        }
        self.host_mark_dirty();
    }

    fn dispatch_chat_click_preamble_shared(&mut self, hit: AIChatHit) -> ChatClickDispatch {
        let now_ms = self.host_now_ms();
        let out = run_chat_click_step(self.host_editor_state_mut(), hit, now_ms);
        if out.blank_press {
            self.picker_blur_text_inputs();
        }
        if out.rotate_owner {
            self.ix_on_action(HostInteractionAction::RotateChatOwner);
        }
        if out.clear_picker_hover {
            self.ix_on_action(HostInteractionAction::ClearChatPickerHover);
        }
        if out.dirty {
            self.host_mark_dirty();
        }
        if let Some(handled) = out.handled {
            return ChatClickDispatch::Done(handled);
        }
        match out.host_action {
            Some(action) => ChatClickDispatch::HostAction(action),
            None => ChatClickDispatch::Done(false),
        }
    }

    fn begin_code_selection_press_shared(&mut self, anchor: usize) {
        host_input_flow::begin_code_selection_press(self.host_editor_state_mut(), anchor);
        *self.ix_code_selection_drag_mut() = Some(CodeSelectionDragState { anchor });
        self.host_mark_dirty();
    }

    fn dispatch_property_panel_action_press_shared(
        &mut self,
        panel: &PropertyPanel,
        property_rect: Rect,
        point: Point2D,
        action: PropertyPanelAction,
    ) {
        host_input_flow::set_property_action_pressed_button(
            self.host_editor_state_mut(),
            panel,
            property_rect,
            point,
            &action,
        );
        self.picker_commit_property_focus();
        match try_apply_property_color_picker_action(self.host_editor_state_mut(), action, point.y)
        {
            Ok(()) => self.host_mark_dirty(),
            Err(action) => self.ix_on_action(HostInteractionAction::ApplyPropertyAction(action)),
        }
    }

    fn try_commit_enter_focus_shared(&mut self) -> bool {
        let Some(target) =
            host_keyboard_flow::classify_enter_focus_commit(self.host_editor_state_mut())
        else {
            return false;
        };
        match target {
            EnterFocusCommit::BlurredVariablesSearch => self.host_mark_dirty(),
            EnterFocusCommit::VariablesHeader => {
                self.ix_on_action(HostInteractionAction::CommitVariablesHeader);
            }
            EnterFocusCommit::VariableRow => {
                self.ix_on_action(HostInteractionAction::CommitVariableRow);
            }
            EnterFocusCommit::EffectParam => {
                self.ix_on_action(HostInteractionAction::CommitEffectParam);
            }
            EnterFocusCommit::Property => self.picker_commit_property_focus(),
        }
        true
    }

    fn finish_home_template_draft_shared(&mut self, template_id: &'static str) {
        let now_ms = self.host_now_ms();
        if host_keyboard_flow::finish_home_template_draft_entry(
            self.host_editor_state_mut(),
            template_id,
            now_ms,
        ) {
            self.ix_on_action(HostInteractionAction::QueueDraftRefine);
        }
        let (_, _, vw, vh) = self.ix_flags();
        if vw > 0.0 && vh > 0.0 {
            self.ix_on_action(HostInteractionAction::ApplyWorkspaceFit(vw, vh));
        }
        self.host_mark_dirty();
    }

    fn commit_deferred_pressed_button_shared(
        &mut self,
        pressed: Option<ButtonPressTarget>,
        take_over_browser: bool,
    ) {
        match pressed {
            Some(ButtonPressTarget::FontWeightPicker(index)) => {
                if let Some(choice) = FontWeightChoice::ALL.get(index).copied() {
                    self.ix_on_action(HostInteractionAction::ApplyPropertyAction(
                        PropertyPanelAction::SetFontWeight(choice),
                    ));
                }
            }
            Some(ButtonPressTarget::AgentSettings(AgentSettingsButton::ImageProviderOption {
                index,
                provider,
            })) => {
                host_input_flow::apply_deferred_image_provider_option(
                    self.host_editor_state_mut(),
                    index,
                    provider,
                    take_over_browser,
                );
                self.ix_on_action(HostInteractionAction::FocusImageGenProfile(
                    index,
                    ImageGenField::Name,
                ));
            }
            _ => {}
        }
    }

    fn dispatch_missing_fonts_press_shared(
        &mut self,
        panel_rect: Rect,
        viewport_rect: Rect,
        point: Point2D,
    ) -> bool {
        if !missing_fonts_flow::press(
            self.host_editor_state_mut(),
            panel_rect,
            viewport_rect,
            point,
        ) {
            return false;
        }
        self.host_mark_dirty();
        true
    }

    fn use_workspace_variant_shared(&mut self, index: usize, vw: f32, vh: f32) -> bool {
        let Some(changed) =
            op_editor_core::use_workspace_variant(self.host_editor_state_mut(), index)
        else {
            return false;
        };
        self.host_mark_dirty();
        self.ix_on_action(HostInteractionAction::ApplyWorkspaceFit(vw, vh));
        changed
    }
}

impl<T: HostInteractionSurface + ?Sized> HostInteractionExt for T {}

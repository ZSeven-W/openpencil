//! Shared host-dispatch bridge traits for Pen/Path-anchor editing,
//! VariablesPanel press/row/preset handling, and Image-panel popover dispatch.
//!
//! Eliminates identical `WidgetHostNative` / `WidgetHost` wrapper boilerplate
//! by implementing the shared orchestration once over small host-accessor
//! traits (`*HostSurface`) that extend [`EditorHostSurface`].

use jian_ops_schema::variable::{VariableKind, VariableScalar};
use op_editor_core::editor_ui_state::ThemePresetIo;
use op_editor_core::host_drag_state::{AnchorDragTarget, PathAnchorDragState};
use op_editor_core::host_image_panel_transitions as image_ops;
use op_editor_core::host_variables_transitions as vars_flow;
use op_editor_core::EditorState;

use crate::widgets::host_surface_bridge::EditorHostSurface;
use crate::widgets::image_panel_flow::{
    self as image_panel_flow, ImageInputDragMove, ImagePanelKeyOp, ImagePopoverPressOutcome,
};
use crate::widgets::image_popover_input_flow::{self as image_input_flow, ImageInputSelectionDrag};
use crate::widgets::pen_press_flow::{
    self as pen_flow, OpenPathAnchorMenuOutcome, PathAnchorMenuPressOutcome,
};
use crate::widgets::property_panel_image_assets::{
    ImagePopoverInputGeometry, ImagePopoverInputKind,
};
use crate::widgets::variables_panel::{VariablesPanel, VariablesResizeEdge};
use crate::widgets::variables_panel_flow::{self as vars_panel_flow, VariablesPanelDispatch};
use crate::widgets::variables_preset_flow as preset_flow;
use crate::widgets::variables_row_flow as row_flow;
use crate::widgets::{PresetMenuHit, PropertyPanelAction, ThemePresetMenu};
use crate::{Point2D, Rect};

// =========================================================================
// 1. Pen / Path-anchor editing host bridge
// =========================================================================

pub trait PenHostSurface: EditorHostSurface {
    fn pen_shift_held(&self) -> bool;
    fn pen_anchor_hit(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<(String, usize, AnchorDragTarget)>;
    fn pen_anchor_drag_active(&self) -> bool;
    fn pen_anchor_drag_take(&mut self) -> Option<PathAnchorDragState>;
    fn pen_anchor_drag_set(&mut self, drag: Option<PathAnchorDragState>);
    fn pen_collab_allows_mutation(&mut self) -> bool {
        true
    }
}

pub trait PenHostExt: PenHostSurface {
    fn try_path_anchor_press(&mut self, x: f32, y: f32, viewport_w: f32, viewport_h: f32) -> bool {
        let Some((node_id, anchor_index, target)) =
            self.pen_anchor_hit(x, y, viewport_w, viewport_h)
        else {
            return false;
        };
        if !self.pen_collab_allows_mutation() {
            return true;
        }
        let drag = pen_flow::begin_path_anchor_drag(
            self.host_editor_state(),
            self.host_layout_scene(),
            &node_id,
            anchor_index,
            target,
            Point2D::new(x, y),
            self.pen_shift_held(),
        );
        self.pen_anchor_drag_set(Some(drag));
        true
    }

    fn apply_path_anchor_drag_move(&mut self, x: f32, y: f32) -> bool {
        if !self.pen_anchor_drag_active() {
            return false;
        }
        if !self.pen_collab_allows_mutation() {
            self.pen_anchor_drag_set(None);
            return true;
        }
        self.host_refresh_layout_scene();
        let Some(mut drag) = self.pen_anchor_drag_take() else {
            return false;
        };
        let (state, scene) = self.host_state_and_scene_mut();
        let dirty =
            pen_flow::step_path_anchor_drag_move(state, scene, &mut drag, Point2D::new(x, y));
        self.pen_anchor_drag_set(Some(drag));
        if dirty {
            self.host_mark_dirty();
        }
        true
    }

    fn try_open_path_anchor_menu(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let point = Point2D::new(x, y);
        if !pen_flow::can_open_path_anchor_menu(
            self.host_editor_state(),
            point,
            viewport_w,
            viewport_h,
        ) {
            return false;
        }
        self.host_refresh_layout_scene();
        let (state, scene) = self.host_state_and_scene_mut();
        match pen_flow::try_open_path_anchor_menu(state, scene, point, viewport_w, viewport_h) {
            OpenPathAnchorMenuOutcome::Opened => {
                self.host_mark_dirty();
                true
            }
            OpenPathAnchorMenuOutcome::ClosedExisting => {
                self.host_mark_dirty();
                false
            }
            OpenPathAnchorMenuOutcome::Ignored => false,
        }
    }

    fn dispatch_path_anchor_menu_press(&mut self, x: f32, y: f32) -> bool {
        match pen_flow::press_path_anchor_menu(self.host_editor_state_mut(), Point2D::new(x, y)) {
            PathAnchorMenuPressOutcome::Inactive => false,
            PathAnchorMenuPressOutcome::Swallow => true,
            PathAnchorMenuPressOutcome::ClosedOutside => {
                self.host_mark_dirty();
                false
            }
            PathAnchorMenuPressOutcome::Action {
                node_id,
                anchor_index,
                action,
            } => {
                if !self.pen_collab_allows_mutation() {
                    self.host_editor_state_mut().ui.path_anchor_menu = None;
                    return true;
                }
                pen_flow::apply_path_anchor_menu_action(
                    self.host_editor_state_mut(),
                    node_id,
                    anchor_index,
                    action,
                );
                self.host_mark_dirty();
                true
            }
        }
    }

    fn update_path_anchor_menu_hover(&mut self, x: f32, y: f32) -> bool {
        if pen_flow::update_path_anchor_menu_hover(self.host_editor_state_mut(), Point2D::new(x, y))
        {
            self.host_mark_dirty();
            true
        } else {
            false
        }
    }
}

impl<T: PenHostSurface + ?Sized> PenHostExt for T {}

// =========================================================================
// 2. VariablesPanel press + row-cell + theme-preset dropdown host bridge
// =========================================================================

pub trait VariablesHostSurface: EditorHostSurface {
    fn vars_panel_rect(&self, viewport_w: f32, viewport_h: f32) -> Option<Rect>;
    fn vars_set_resize(&mut self, edge: VariablesResizeEdge);
    fn vars_blur_text_inputs(&mut self);
    fn vars_commit_property_focus(&mut self);
    fn vars_commit_header_focus(&mut self);
    fn vars_commit_row_focus(&mut self);
    fn vars_collab_allows_mutation(&mut self) -> bool {
        true
    }
}

pub trait VariablesHostExt: VariablesHostSurface {
    fn close_variable_menus(&mut self) {
        vars_flow::close_variable_menus(&mut self.host_editor_state_mut().editor_ui);
    }

    fn add_variable_entry(
        &mut self,
        base: &str,
        kind: VariableKind,
        default: VariableScalar,
    ) -> bool {
        if !self.vars_collab_allows_mutation() {
            return true;
        }
        let now_ms = self.host_now_ms();
        vars_flow::add_variable(self.host_editor_state_mut(), base, kind, default, now_ms);
        self.host_mark_dirty();
        true
    }

    fn dispatch_variables_panel_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !self.host_editor_state().editor_ui.variables_panel_open {
            return false;
        }
        let Some(vars_rect) = self.vars_panel_rect(viewport_width, viewport_height) else {
            return false;
        };
        let point = Point2D::new(x, y);
        if !vars_rect.contains(point) {
            return false;
        }
        let vars = VariablesPanel::for_editor(self.host_editor_state());
        let Some(hit) = vars.hit_test(vars_rect, point) else {
            self.vars_blur_text_inputs();
            self.close_variable_menus();
            self.host_mark_dirty();
            return true;
        };
        let pressed = vars
            .hover_at(vars_rect, point)
            .map(op_editor_core::ButtonPressTarget::VariablesPanel);
        self.host_editor_state_mut().editor_ui.pressed_button = pressed;
        self.vars_commit_property_focus();
        if vars_panel_flow::is_edit_intent(&hit) && !self.vars_collab_allows_mutation() {
            self.close_variable_menus();
            return true;
        }
        let now_ms = self.host_now_ms();
        let added = matches!(hit, super::variables_panel::VariablesPanelHit::AddVariant);
        match vars_panel_flow::apply_hit(self.host_editor_state_mut(), hit, now_ms) {
            VariablesPanelDispatch::Handled => {
                if added {
                    let state = self.host_editor_state_mut();
                    state.editor_ui.variables_scroll_x =
                        VariablesPanel::for_editor(state).columns(vars_rect).max;
                }
                self.host_mark_dirty();
                true
            }
            VariablesPanelDispatch::StartColumnDrag => {
                vars.columns(vars_rect)
                    .start_drag(self.host_editor_state_mut(), x);
                self.host_mark_dirty();
                true
            }
            VariablesPanelDispatch::StartResize(edge) => {
                self.vars_set_resize(edge);
                true
            }
            VariablesPanelDispatch::ToggleRowMenu(idx) => self.toggle_variable_row_menu(idx),
            VariablesPanelDispatch::StartRowRename(idx) => self.start_variable_row_rename(idx),
            VariablesPanelDispatch::DeleteRow(idx) => self.delete_variable_row(idx),
            VariablesPanelDispatch::PressColorSwatch { row, variant } => {
                self.press_variable_color_swatch(row, variant, x, y)
            }
            VariablesPanelDispatch::AddVariable {
                base,
                kind,
                default,
            } => self.add_variable_entry(base, kind, default),
            VariablesPanelDispatch::PressNameCell(idx) => self.press_variable_name_cell(idx),
            VariablesPanelDispatch::PressValueCell { row, variant } => {
                self.press_variable_value_cell(row, variant, x, y)
            }
            VariablesPanelDispatch::PressRow(idx) => self.press_variable_row(idx, x, y),
        }
    }

    fn press_variable_name_cell(&mut self, idx: usize) -> bool {
        if !self.vars_collab_allows_mutation() {
            return true;
        }
        let now_ms = self.host_now_ms();
        let is_double = matches!(
            self.host_editor_state().editor_ui.last_variable_name_click,
            Some((prev, t)) if prev == idx && now_ms.saturating_sub(t) < 400
        );
        if is_double {
            self.vars_commit_property_focus();
            self.vars_commit_row_focus();
        }
        row_flow::press_name_cell(self.host_editor_state_mut(), idx, now_ms, |_| {});
        self.host_mark_dirty();
        true
    }

    fn press_variable_row(&mut self, idx: usize, x: f32, y: f32) -> bool {
        if !self.vars_collab_allows_mutation() {
            return true;
        }
        if let Some((_, kind)) = row_flow::variable_at(self.host_editor_state(), idx) {
            self.vars_commit_property_focus();
            if matches!(kind, VariableKind::Number | VariableKind::String) {
                self.vars_commit_row_focus();
            }
            let now_ms = self.host_now_ms();
            row_flow::press_row(
                self.host_editor_state_mut(),
                idx,
                x,
                y,
                now_ms,
                |_| {},
                |_| {},
            );
            self.host_mark_dirty();
        }
        true
    }

    fn press_variable_color_swatch(&mut self, idx: usize, variant: usize, x: f32, y: f32) -> bool {
        if !self.vars_collab_allows_mutation() {
            return true;
        }
        if row_flow::variable_at(self.host_editor_state(), idx).is_some() {
            self.vars_commit_property_focus();
            self.vars_commit_row_focus();
            row_flow::press_color_swatch(self.host_editor_state_mut(), idx, variant, x, y, |_| {});
            self.host_mark_dirty();
        }
        true
    }

    fn toggle_variable_row_menu(&mut self, idx: usize) -> bool {
        self.vars_commit_property_focus();
        self.vars_commit_header_focus();
        self.vars_commit_row_focus();
        row_flow::toggle_row_menu(self.host_editor_state_mut(), idx, |_| {});
        self.host_mark_dirty();
        true
    }

    fn start_variable_row_rename(&mut self, idx: usize) -> bool {
        if !self.vars_collab_allows_mutation() {
            return true;
        }
        if row_flow::variable_at(self.host_editor_state(), idx).is_some() {
            self.vars_commit_property_focus();
            self.vars_commit_header_focus();
            self.vars_commit_row_focus();
        }
        let now_ms = self.host_now_ms();
        row_flow::start_row_rename(self.host_editor_state_mut(), idx, now_ms, |_| {});
        self.host_mark_dirty();
        true
    }

    fn delete_variable_row(&mut self, idx: usize) -> bool {
        if !self.vars_collab_allows_mutation() {
            return true;
        }
        if row_flow::variable_at(self.host_editor_state(), idx).is_some() {
            self.vars_commit_property_focus();
            self.vars_commit_header_focus();
        }
        row_flow::delete_row(self.host_editor_state_mut(), idx, |_| {});
        self.host_mark_dirty();
        true
    }

    fn press_variable_value_cell(&mut self, idx: usize, variant: usize, x: f32, y: f32) -> bool {
        if !self.vars_collab_allows_mutation() {
            return true;
        }
        let Some((_, kind)) = row_flow::variable_at(self.host_editor_state(), idx) else {
            return true;
        };
        self.vars_commit_property_focus();
        if !matches!(kind, VariableKind::Boolean) {
            self.vars_commit_row_focus();
        }
        let now_ms = self.host_now_ms();
        row_flow::press_value_cell(
            self.host_editor_state_mut(),
            idx,
            variant,
            Point2D::new(x, y),
            now_ms,
            |_| {},
            |_| {},
        );
        self.host_mark_dirty();
        true
    }

    fn variables_preset_menu_with_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<(ThemePresetMenu, Rect)> {
        let panel_rect = self.vars_panel_rect(viewport_w, viewport_h)?;
        preset_flow::open_menu_with_rect(self.host_editor_state(), panel_rect)
    }

    fn update_variables_preset_menu_hover(
        &mut self,
        x: f32,
        viewport_w: f32,
        viewport_h: f32,
        y: f32,
    ) -> bool {
        let Some((menu, menu_rect)) = self.variables_preset_menu_with_rect(viewport_w, viewport_h)
        else {
            return false;
        };
        let (changed, inside) = preset_flow::update_hover(
            self.host_editor_state_mut(),
            &menu,
            menu_rect,
            Point2D::new(x, y),
        );
        if changed {
            self.host_mark_dirty();
        }
        inside
    }

    fn dispatch_variables_preset_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let panel_rect = self.vars_panel_rect(viewport_w, viewport_h);
        let hit = match preset_flow::probe_menu_press(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
        ) {
            preset_flow::PresetMenuPressProbe::NotOpen => return false,
            preset_flow::PresetMenuPressProbe::Outside { closed_menu } => {
                if closed_menu {
                    self.host_mark_dirty();
                }
                return false;
            }
            preset_flow::PresetMenuPressProbe::Hit(hit) => hit,
        };
        let now_ms = self.host_now_ms();
        match hit {
            PresetMenuHit::SaveCurrent => {
                self.vars_commit_property_focus();
                self.vars_commit_header_focus();
                self.vars_commit_row_focus();
                preset_flow::begin_save_current(self.host_editor_state_mut(), now_ms);
            }
            PresetMenuHit::NameInput | PresetMenuHit::Blank => {}
            PresetMenuHit::Load(idx) => {
                if !self.vars_collab_allows_mutation() {
                    preset_flow::close_menu(self.host_editor_state_mut());
                    return true;
                }
                self.vars_commit_property_focus();
                preset_flow::apply_load_preset(self.host_editor_state_mut(), idx);
            }
            PresetMenuHit::Delete(idx) => {
                preset_flow::apply_delete_preset(self.host_editor_state_mut(), idx);
            }
            PresetMenuHit::Import => {
                if !self.vars_collab_allows_mutation() {
                    preset_flow::close_menu(self.host_editor_state_mut());
                    return true;
                }
                preset_flow::queue_preset_io(self.host_editor_state_mut(), ThemePresetIo::Import);
            }
            PresetMenuHit::Export => {
                preset_flow::queue_preset_io(self.host_editor_state_mut(), ThemePresetIo::Export);
            }
        }
        self.host_mark_dirty();
        true
    }

    fn commit_variables_preset_name_if_any(&mut self) -> bool {
        let now_ms = self.host_now_ms();
        let Some(saved) = preset_flow::commit_name_if_active(self.host_editor_state_mut(), now_ms)
        else {
            return false;
        };
        if saved {
            self.host_mark_dirty();
        }
        true
    }

    fn escape_variables_preset_name(&mut self) -> bool {
        if preset_flow::escape_name_if_active(self.host_editor_state_mut()) {
            self.host_mark_dirty();
            true
        } else {
            false
        }
    }
}

impl<T: VariablesHostSurface + ?Sized> VariablesHostExt for T {}

// =========================================================================
// 3. Image-panel popover dispatch + input-selection drag host bridge
// =========================================================================

/// Split mutable borrow returned by [`ImagePanelHostSurface::img_split_state_drag_geom`].
pub type ImageSplitState<'a> = (
    &'a mut EditorState,
    &'a mut Option<ImageInputSelectionDrag>,
    Option<&'a ImagePopoverInputGeometry>,
);

pub trait ImagePanelHostSurface: EditorHostSurface {
    fn img_shift_held(&self) -> bool;
    fn img_last_viewport(&self) -> (f32, f32);
    fn img_property_rect(&self, viewport_w: f32, viewport_h: f32) -> Rect;
    fn img_input_geometry(&self) -> Option<&ImagePopoverInputGeometry>;
    fn img_input_drag(&self) -> Option<ImageInputSelectionDrag>;
    fn img_input_drag_set(&mut self, drag: Option<ImageInputSelectionDrag>);
    fn img_split_state_drag_geom(&mut self) -> ImageSplitState<'_>;
    fn img_blur_text_inputs(&mut self);
    fn img_commit_tile_scale_focus(&mut self);
    fn img_apply_property_action(&mut self, action: PropertyPanelAction);
    fn img_collab_allows_external_assets(&mut self) -> bool {
        true
    }
}

pub trait ImagePanelHostExt: ImagePanelHostSurface {
    fn toggle_image_search_popover(&mut self) {
        self.toggle_image_popover_shared(false);
    }

    fn toggle_image_generate_popover(&mut self) {
        self.toggle_image_popover_shared(true);
    }

    fn toggle_image_popover_shared(&mut self, generate: bool) {
        let opening = if generate {
            !self.host_editor_state().editor_ui.image_panel.generate_open
        } else {
            !self.host_editor_state().editor_ui.image_panel.search_open
        };
        let seed = image_ops::selected_image_seed(self.host_editor_state(), generate);
        self.clear_image_input_selection_drag();
        if opening {
            self.img_blur_text_inputs();
        }
        let now_ms = self.host_now_ms();
        if generate {
            image_ops::apply_image_generate_toggle(
                self.host_editor_state_mut(),
                opening,
                seed,
                now_ms,
            );
        } else {
            image_ops::apply_image_search_toggle(
                self.host_editor_state_mut(),
                opening,
                seed,
                now_ms,
            );
        }
        self.img_commit_tile_scale_focus();
        image_ops::close_other_property_popovers_for_image(
            &mut self.host_editor_state_mut().editor_ui,
        );
    }

    fn run_image_search(&mut self) {
        image_ops::run_image_search(self.host_editor_state_mut());
    }

    fn select_image_search_result(&mut self, index: usize) {
        if let Some(url) = image_ops::image_search_result_url(self.host_editor_state(), index) {
            self.write_selected_image_src(&url);
            self.clear_image_input_selection_drag();
            self.host_editor_state_mut()
                .editor_ui
                .image_panel
                .close_popovers();
        }
    }

    fn run_image_generate(&mut self) {
        image_ops::run_image_generate(self.host_editor_state_mut());
    }

    fn apply_generated_image(&mut self) {
        if let Some(url) = image_ops::generated_preview_url(self.host_editor_state()) {
            self.write_selected_image_src(&url);
            self.clear_image_input_selection_drag();
            self.host_editor_state_mut()
                .editor_ui
                .image_panel
                .close_popovers();
        }
    }

    fn retry_image_generate(&mut self) {
        image_ops::retry_image_generate(self.host_editor_state_mut());
    }

    fn open_image_gen_settings(&mut self) {
        self.clear_image_input_selection_drag();
        image_ops::open_image_gen_settings(self.host_editor_state_mut());
    }

    fn write_selected_image_src(&mut self, src: &str) {
        if !self.img_collab_allows_external_assets() {
            return;
        }
        if image_ops::write_selected_image_src(self.host_editor_state_mut(), src) {
            self.host_mark_dirty();
        }
    }

    fn run_image_panel_key_op(&mut self, op: ImagePanelKeyOp) -> bool {
        let now_ms = self.host_now_ms();
        let effect = image_panel_flow::apply_key_op(self.host_editor_state_mut(), op, now_ms);
        if effect.changed {
            self.host_mark_dirty();
        }
        effect.consumed
    }

    fn apply_image_panel_text(&mut self, c: char) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::Text(c))
    }

    fn apply_image_panel_backspace(&mut self) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::Backspace)
    }

    fn apply_image_panel_delete(&mut self) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::Delete)
    }

    fn host_apply_image_panel_caret(&mut self, forward: bool, extend: bool) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::Caret { forward, extend })
    }

    fn host_apply_image_panel_edge(&mut self, end: bool, extend: bool) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::Edge { end, extend })
    }

    fn apply_image_panel_select_all(&mut self) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::SelectAll)
    }

    fn apply_image_panel_send(&mut self) -> bool {
        let (consumed, dirty) = image_panel_flow::apply_send(self.host_editor_state_mut());
        if dirty {
            self.host_mark_dirty();
        }
        consumed
    }

    fn close_image_popovers_for_higher_overlay(&mut self) -> bool {
        self.clear_image_input_selection_drag();
        if self.host_editor_state().editor_ui.image_fill_popover_open {
            self.img_commit_tile_scale_focus();
        }
        let changed =
            image_ops::close_image_popovers_for_higher_overlay(self.host_editor_state_mut());
        if changed {
            self.host_mark_dirty();
        }
        changed
    }

    fn dismiss_image_popovers_on_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !image_panel_flow::popovers_open(self.host_editor_state()) {
            return false;
        }
        self.host_refresh_layout_scene();
        let rect = self.img_property_rect(viewport_width, viewport_height);
        let outcome = {
            let (state, _, geom) = self.img_split_state_drag_geom();
            image_panel_flow::press_open_popovers(state, geom, rect, Point2D::new(x, y))
        };
        match outcome {
            ImagePopoverPressOutcome::PropertyAction(action) => {
                self.img_apply_property_action(action)
            }
            ImagePopoverPressOutcome::BeginInputDrag { kind, offset } => {
                self.begin_image_input_selection_drag(kind, offset);
            }
            ImagePopoverPressOutcome::Swallow => {}
            ImagePopoverPressOutcome::Dismissed => {
                self.clear_image_input_selection_drag();
                self.host_mark_dirty();
            }
        }
        true
    }

    fn cached_image_input_caret_rect(&self) -> Option<Rect> {
        image_input_flow::cached_caret_rect(self.host_editor_state(), self.img_input_geometry())
    }

    fn begin_image_input_selection_drag(
        &mut self,
        kind: ImagePopoverInputKind,
        offset: usize,
    ) -> bool {
        let shift = self.img_shift_held();
        let now_ms = self.host_now_ms();
        let Some(drag) = image_input_flow::begin_selection_drag(
            self.host_editor_state_mut(),
            kind,
            offset,
            shift,
            now_ms,
        ) else {
            return false;
        };
        self.img_input_drag_set(Some(drag));
        self.host_mark_dirty();
        true
    }

    fn apply_image_input_selection_drag_cursor_move(&mut self, x: f32, y: f32) -> bool {
        let Some(drag) = self.img_input_drag() else {
            return false;
        };
        let point = Point2D::new(x, y);
        let needs_refresh = image_input_flow::cached_drag_offset(
            self.host_editor_state(),
            self.img_input_geometry(),
            drag.kind,
            point,
        )
        .is_none();
        if needs_refresh {
            self.host_refresh_layout_scene();
        }
        let (vw, vh) = self.img_last_viewport();
        let rect = self.img_property_rect(vw, vh);
        let now_ms = self.host_now_ms();
        let move_res = {
            let (state, drag_slot, geom) = self.img_split_state_drag_geom();
            image_panel_flow::cursor_move_input_drag(
                state,
                drag_slot,
                geom,
                rect,
                point,
                now_ms,
                |_| {},
            )
        };
        match move_res {
            ImageInputDragMove::Handled { dirty } => {
                if dirty {
                    self.host_mark_dirty();
                }
                true
            }
            ImageInputDragMove::Inactive | ImageInputDragMove::Dropped => false,
        }
    }

    fn drag_image_input_selection_to(
        &mut self,
        drag: ImageInputSelectionDrag,
        focus: usize,
    ) -> bool {
        let now_ms = self.host_now_ms();
        let Some(changed) =
            image_input_flow::drag_selection_to(self.host_editor_state_mut(), drag, focus, now_ms)
        else {
            return false;
        };
        if changed {
            self.host_mark_dirty();
        }
        true
    }

    fn clear_image_input_selection_drag(&mut self) {
        self.img_input_drag_set(None);
    }
}

impl<T: ImagePanelHostSurface + ?Sized> ImagePanelHostExt for T {}

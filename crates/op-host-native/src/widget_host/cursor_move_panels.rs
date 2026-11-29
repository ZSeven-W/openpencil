//! `apply_cursor_move` tier 2 — floating-panel drags + panel hover, and
//! tier 3 — the in-flight property / text-selection / node drags.
//!
//! Tier 2 keeps the paint Z-order of the floating panels (design-md,
//! component browser, icon picker, dropdown overlays, variables preset
//! menu, variables panel). A panel whose hover changed but which does NOT
//! own the point folds its repaint into `higher_overlay_hover_changed` and
//! falls through, so a lower surface can still claim the move.
//!
//! Tier 3 is pointer capture: once one of these drags is live it owns the
//! cursor until release.

use super::cursor_move_ctx::CursorMoveCtx;
use super::WidgetHostNative;
use op_editor_ui::widgets::floating_panel_hover_flow::{self as panel_hover, FloatingHoverOutcome};
use op_editor_ui::widgets::host_dispatch_bridge::ImagePanelHostExt;
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::widgets::host_surface_bridge::ImageCropHostExt;
use op_editor_ui::widgets::{CollabPanel, PropertyPanel};
use op_editor_ui::{Point2D, Rect};

impl WidgetHostNative {
    fn fold_floating_hover(
        &mut self,
        outcome: FloatingHoverOutcome,
        chat_or_picker_owns_point: bool,
        higher_overlay_hover_changed: &mut bool,
    ) -> Option<bool> {
        match outcome {
            FloatingHoverOutcome::Claimed { dirty } => {
                if dirty {
                    self.mark_dirty();
                }
                self.clear_lower_overlay_hover();
                Some(true)
            }
            FloatingHoverOutcome::OutsideChanged => {
                self.mark_dirty();
                if !chat_or_picker_owns_point {
                    return Some(true);
                }
                *higher_overlay_hover_changed = true;
                None
            }
            FloatingHoverOutcome::OutsideUnchanged => None,
        }
    }

    /// `None` — no floating panel consumed the move.
    pub(in crate::widget_host) fn cursor_move_floating_panel_tiers(
        &mut self,
        x: f32,
        y: f32,
        chat_or_picker_owns_point: bool,
        higher_overlay_hover_changed: &mut bool,
    ) -> Option<bool> {
        let point = Point2D::new(x, y);
        let (vw, vh) = (self.last_viewport_w, self.last_viewport_h);
        if let Some(d) = self.design_md_drag {
            self.editor_state.editor_ui.design_md_panel.pos = Some((x - d.grab_dx, y - d.grab_dy));
            self.mark_dirty();
            return Some(true);
        }
        if self.editor_state.editor_ui.design_md_panel.open {
            if let Some(rect) = self.design_md_panel_rect(vw, vh) {
                let outcome = panel_hover::hover_design_md(&mut self.editor_state, rect, point);
                if let Some(r) = self.fold_floating_hover(
                    outcome,
                    chat_or_picker_owns_point,
                    higher_overlay_hover_changed,
                ) {
                    return Some(r);
                }
            }
        }
        if let Some(rect) = self.scene_template_panel_rect(vw, vh) {
            match panel_hover::hover_scene_template(&mut self.editor_state, rect, point) {
                FloatingHoverOutcome::Claimed { dirty } => {
                    if dirty {
                        self.mark_dirty();
                    }
                    self.clear_lower_overlay_hover();
                    return Some(true);
                }
                FloatingHoverOutcome::OutsideChanged => self.mark_dirty(),
                FloatingHoverOutcome::OutsideUnchanged => {}
            }
        }
        if let Some(rect) = self.prompt_center_panel_rect(vw, vh) {
            let outcome = panel_hover::hover_prompt_center(&mut self.editor_state, rect, point);
            if let Some(r) = self.fold_floating_hover(
                outcome,
                chat_or_picker_owns_point,
                higher_overlay_hover_changed,
            ) {
                return Some(r);
            }
        }
        if let Some(d) = self.component_browser_drag {
            self.editor_state.editor_ui.component_browser_pos =
                Some((x - d.grab_dx, y - d.grab_dy));
            self.mark_dirty();
            return Some(true);
        }
        if self.editor_state.editor_ui.component_browser_open {
            if let Some(rect) = self.component_browser_panel_rect(vw, vh) {
                let outcome =
                    panel_hover::hover_component_browser(&mut self.editor_state, rect, point);
                if let Some(r) = self.fold_floating_hover(
                    outcome,
                    chat_or_picker_owns_point,
                    higher_overlay_hover_changed,
                ) {
                    return Some(r);
                }
            }
        }
        if let Some(d) = self.icon_picker_drag {
            self.editor_state.editor_ui.icon_picker_panel_pos =
                Some((x - d.grab_dx, y - d.grab_dy));
            self.mark_dirty();
            return Some(true);
        }
        if self.editor_state.editor_ui.icon_picker.open {
            if let Some(rect) = self.icon_picker_panel_rect(vw, vh) {
                let outcome = panel_hover::hover_icon_picker(&mut self.editor_state, rect, point);
                if let Some(r) = self.fold_floating_hover(
                    outcome,
                    chat_or_picker_owns_point,
                    higher_overlay_hover_changed,
                ) {
                    return Some(r);
                }
            }
        }
        if self
            .collab_panel_probe_at(point)
            .is_some_and(|(rect, _)| rect.contains(point))
        {
            return None;
        }
        if self.over_dropdown_overlay(x, y, vw, vh) {
            self.update_dropdown_hover(x, y, false);
            self.clear_chat_and_lower_hover();
            return Some(true);
        }
        if !chat_or_picker_owns_point
            && self.editor_state.editor_ui.variables_preset_menu_open
            && self.update_variables_preset_menu_hover(x, vw, vh, y)
        {
            self.clear_lower_overlay_hover();
            return Some(true);
        }
        if !chat_or_picker_owns_point && self.editor_state.editor_ui.variables_panel_open {
            let rect = self.variables_panel_rect(vw, vh);
            match panel_hover::hover_variables_panel(
                &mut self.editor_state,
                rect,
                point,
                self.now_ms,
            ) {
                FloatingHoverOutcome::Claimed { dirty } => {
                    if dirty {
                        self.mark_dirty();
                    }
                    self.clear_lower_overlay_hover();
                    return Some(true);
                }
                FloatingHoverOutcome::OutsideChanged => {
                    self.mark_dirty();
                    return Some(true);
                }
                FloatingHoverOutcome::OutsideUnchanged => {}
            }
        }
        None
    }

    pub(in crate::widget_host) fn cursor_move_collab_panel(
        &mut self,
        ctx: &mut CursorMoveCtx,
    ) -> Option<bool> {
        if !self.editor_state.editor_ui.collab.panel.open {
            return None;
        }
        let (panel_rect, _) = self.collab_panel_probe_at(ctx.point)?;
        match panel_hover::hover_collab_panel(&mut self.editor_state, panel_rect, ctx.point)? {
            FloatingHoverOutcome::Claimed { dirty } => {
                if dirty {
                    self.mark_dirty();
                }
                self.clear_hover_below_collab_panel();
                Some(true)
            }
            FloatingHoverOutcome::OutsideChanged => {
                self.mark_dirty();
                if ctx.chat_or_picker_owns_point {
                    ctx.upper_hover_changed = true;
                    None
                } else {
                    Some(true)
                }
            }
            FloatingHoverOutcome::OutsideUnchanged => None,
        }
    }

    fn collab_panel_probe_at(
        &self,
        point: Point2D,
    ) -> Option<(Rect, Option<op_editor_core::CollabPanelHover>)> {
        let ui = &self.editor_state.editor_ui;
        CollabPanel::for_editor_ui(ui).map(|panel| {
            let panel_rect =
                op_editor_ui::widgets::touch_overlay_geometry::collaboration_panel_rect(
                    &self.editor_state,
                    &panel,
                    self.last_viewport_w,
                    self.last_viewport_h,
                );
            (panel_rect, panel.hover_at(panel_rect, point))
        })
    }

    /// `None` — no in-flight drag owns the cursor.
    pub(in crate::widget_host) fn cursor_move_active_drag_tiers(
        &mut self,
        x: f32,
        y: f32,
        property_rect: op_editor_ui::Rect,
        property_panel_probe: &mut Option<Option<PropertyPanel>>,
    ) -> Option<bool> {
        if let Some(field) = self.image_adjustment_drag {
            if let Some(panel) = property_panel_probe.as_ref().and_then(Option::as_ref) {
                if let Some(action) = panel.image_adjustment_drag_action(property_rect, field, x) {
                    self.apply_property_action(action);
                    return Some(true);
                }
            }
        }
        if let Some(effect) = self.effect_radius_drag {
            if let Some(panel) = property_panel_probe.as_ref().and_then(Option::as_ref) {
                if let Some(action) = panel.effect_radius_drag_action(property_rect, effect, x) {
                    self.apply_property_action(action);
                    return Some(true);
                }
            }
        }
        if self.apply_image_input_selection_drag_cursor_move(x, y) {
            return Some(true);
        }
        if self.apply_chat_text_selection_drag_cursor_move(x, y) {
            return Some(true);
        }
        if self.apply_chat_input_selection_drag_cursor_move(x, y) {
            return Some(true);
        }
        if self.apply_text_edit_selection_drag_cursor_move(x, y) {
            return Some(true);
        }
        if self.apply_code_selection_drag_cursor_move(x, y) {
            return Some(true);
        }
        if let Some(consumed) = self.apply_image_crop_drag_cursor_move(x, y) {
            return Some(consumed);
        }
        if let Some(consumed) = self.apply_node_drag_cursor_move(x, y) {
            return Some(consumed);
        }
        // Pen handle-drag minting + rubber-band (`pen_press.rs`).
        if let Some(consumed) = self.apply_pen_cursor_move(x, y) {
            return Some(consumed);
        }
        None
    }
}

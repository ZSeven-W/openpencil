//! Cursor-move + release handling for the floating overlays the web
//! host paints (colour picker, Design-MD / Icon-picker / Component-
//! Browser panels, shape-picker + file-menu dropdowns). Mirrors the
//! corresponding branches of the native host's `widget_host/input.rs`
//! and `geometry.rs::update_dropdown_hover`; lives in a sibling module
//! so the spine file stays lean.

use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::widgets::{CollabPanel, PropertyPanel, TopBar, TOP_BAR_HEIGHT};
use op_editor_ui::{Point2D, Rect};

use super::WidgetHost;

impl WidgetHost {
    /// Patch the live scene's resolved fill / stroke for the active
    /// colour-picker drag without a layout rebuild — the web twin of the
    /// native `try_patch_color_drag`. Returns `true` when the patch
    /// applied (caller flags the live-sync push but skips `mark_dirty`'s
    /// scene rebuild); `false` when the edit is not in the patchable set
    /// (variable-mode, gradient-stop / effect target, or a node not
    /// solid-patchable) and the caller must rebuild.
    ///
    /// Unlike the native host this path performs no instance-write
    /// redirect, so the doc write lands on the anchor directly and the
    /// anchor is exactly what is patched.
    fn try_patch_color_drag(&mut self) -> bool {
        let patched = op_editor_ui::widgets::drag_flow::try_patch_color_drag(
            &self.editor_state,
            &mut self.layout_scene,
            false,
            self.editor_state_dirty,
        );
        if patched {
            self.scene_cache.invalidate();
        }
        patched
    }

    /// Overlay-owned cursor movement: live colour-picker drags, the
    /// floating panels' header drags + hover washes, and the open
    /// dropdowns' row hovers. Returns `true` when the move was
    /// consumed (the caller repaints and skips lower layers).
    pub(in crate::widget_host) fn apply_overlay_cursor_move(
        &mut self,
        x: f32,
        y: f32,
        property_panel: Option<&PropertyPanel>,
        chat_or_picker_owns_point: bool,
        upper_hover_changed: &mut bool,
    ) -> bool {
        // Colour-picker SvBox / HueSlider drag — live HSV updates.
        if let Some(state) = self.editor_state.ui.color_picker.clone() {
            if let Some(kind) = state.drag {
                use op_editor_core::ui_draft::ColorPickerDrag;
                use op_editor_ui::widgets::color_picker::ColorPicker;
                let picker = ColorPicker::for_state(&self.editor_state, state.clone());
                let panel = picker.rect(self.last_viewport_w, self.last_viewport_h);
                let point = Point2D::new(x, y);
                match kind {
                    ColorPickerDrag::SvBox => {
                        let (s, v) = picker.sv_at(panel, point);
                        let _ = self.editor_state.color_picker_set_hsv(state.hue, s, v);
                    }
                    ColorPickerDrag::HueSlider => {
                        let h = picker.hue_at(panel, point);
                        let _ = self
                            .editor_state
                            .color_picker_set_hsv(h, state.sat, state.val);
                    }
                }
                // A solid Fill/Stroke change touches no layout — patch the
                // resolved scene paint in place instead of rebuilding per
                // drag frame. The doc fill still changed, so flag the
                // live-canvas push, but skip the scene rebuild (this is
                // `mark_dirty` minus `editor_state_dirty`).
                if self.try_patch_color_drag() {
                    #[cfg(feature = "web")]
                    {
                        self.doc_sync_dirty = true;
                    }
                } else {
                    self.mark_dirty();
                }
                return true;
            }
            let picker = op_editor_ui::widgets::color_picker::ColorPicker::for_state(
                &self.editor_state,
                state,
            );
            let panel = picker.rect(self.last_viewport_w, self.last_viewport_h);
            if panel.contains(Point2D::new(x, y)) {
                self.clear_chat_and_lower_hover();
                return true;
            }
        }
        use op_editor_ui::widgets::floating_panel_hover_flow::{
            self as panel_hover, FloatingHoverOutcome,
        };
        let point = Point2D::new(x, y);
        let (vw, vh) = (self.last_viewport_w, self.last_viewport_h);
        if let Some(d) = self.design_md_drag {
            self.editor_state.editor_ui.design_md_panel.pos = Some((x - d.grab_dx, y - d.grab_dy));
            self.mark_dirty();
            return true;
        }
        if self.editor_state.editor_ui.design_md_panel.open {
            if let Some(rect) = self.design_md_panel_rect(vw, vh) {
                match panel_hover::hover_design_md(&mut self.editor_state, rect, point) {
                    FloatingHoverOutcome::Claimed { dirty } => {
                        if dirty {
                            self.mark_dirty();
                        }
                        self.clear_hover_below_topmost_panel();
                        return true;
                    }
                    FloatingHoverOutcome::OutsideChanged => {
                        self.mark_dirty();
                        if !chat_or_picker_owns_point {
                            return true;
                        }
                        *upper_hover_changed = true;
                    }
                    FloatingHoverOutcome::OutsideUnchanged => {}
                }
            }
        }
        if let Some(rect) = self.scene_template_panel_rect(vw, vh) {
            match panel_hover::hover_scene_template(&mut self.editor_state, rect, point) {
                FloatingHoverOutcome::Claimed { dirty } => {
                    if dirty {
                        self.mark_dirty();
                    }
                    self.clear_hover_below_topmost_panel();
                    return true;
                }
                FloatingHoverOutcome::OutsideChanged => self.mark_dirty(),
                FloatingHoverOutcome::OutsideUnchanged => {}
            }
        }
        if let Some(rect) = self.prompt_center_panel_rect(vw, vh) {
            match panel_hover::hover_prompt_center(&mut self.editor_state, rect, point) {
                FloatingHoverOutcome::Claimed { dirty } => {
                    if dirty {
                        self.mark_dirty();
                    }
                    self.clear_hover_below_topmost_panel();
                    return true;
                }
                FloatingHoverOutcome::OutsideChanged => {
                    self.mark_dirty();
                    if !chat_or_picker_owns_point {
                        return true;
                    }
                    *upper_hover_changed = true;
                }
                FloatingHoverOutcome::OutsideUnchanged => {}
            }
        }
        if let Some(d) = self.component_browser_drag {
            self.editor_state.editor_ui.component_browser_pos =
                Some((x - d.grab_dx, y - d.grab_dy));
            self.mark_dirty();
            return true;
        }
        if self.editor_state.editor_ui.component_browser_open {
            if let Some(rect) = self.component_browser_panel_rect(vw, vh) {
                match panel_hover::hover_component_browser(&mut self.editor_state, rect, point) {
                    FloatingHoverOutcome::Claimed { dirty } => {
                        if dirty {
                            self.mark_dirty();
                        }
                        self.clear_hover_below_topmost_panel();
                        return true;
                    }
                    FloatingHoverOutcome::OutsideChanged => {
                        self.mark_dirty();
                        if !chat_or_picker_owns_point {
                            return true;
                        }
                        *upper_hover_changed = true;
                    }
                    FloatingHoverOutcome::OutsideUnchanged => {}
                }
            }
        }
        if let Some(d) = self.icon_picker_drag {
            self.editor_state.editor_ui.icon_picker_panel_pos =
                Some((x - d.grab_dx, y - d.grab_dy));
            self.mark_dirty();
            return true;
        }
        if self.editor_state.editor_ui.icon_picker.open {
            if let Some(rect) = self.icon_picker_panel_rect(vw, vh) {
                match panel_hover::hover_icon_picker(&mut self.editor_state, rect, point) {
                    FloatingHoverOutcome::Claimed { dirty } => {
                        if dirty {
                            self.mark_dirty();
                        }
                        self.clear_hover_below_topmost_panel();
                        return true;
                    }
                    FloatingHoverOutcome::OutsideChanged => {
                        self.mark_dirty();
                        if !chat_or_picker_owns_point {
                            return true;
                        }
                        *upper_hover_changed = true;
                    }
                    FloatingHoverOutcome::OutsideUnchanged => {}
                }
            }
        }
        if self
            .collab_panel_probe_at(point)
            .is_some_and(|(rect, _)| rect.contains(point))
        {
            return false;
        }
        let over_dropdown =
            self.over_dropdown_overlay(x, y, self.last_viewport_w, self.last_viewport_h);
        let property_rect = op_editor_ui::Rect {
            origin: Point2D::new(
                self.last_viewport_w - self.editor_state.editor_ui.property_panel_width,
                op_editor_ui::widgets::TOP_BAR_HEIGHT,
            ),
            size: Point2D::new(
                self.editor_state.editor_ui.property_panel_width,
                (self.last_viewport_h - op_editor_ui::widgets::TOP_BAR_HEIGHT).max(0.0),
            ),
        };
        let over_property_dropdown = property_panel.is_some_and(|panel| {
            (self.editor_state.editor_ui.fill_type_picker.open
                && !matches!(
                    panel.fill_type_picker_hit(property_rect, point),
                    op_editor_ui::widgets::shape_picker::SelectHit::Outside
                ))
                || (self.editor_state.editor_ui.effect_add_picker_open
                    && panel.effect_add_menu_contains(property_rect, point))
                || (self.editor_state.editor_ui.compositing_picker.open
                    && panel.compositing_picker_contains(property_rect, point))
        });
        let dropdown_changed = self.update_dropdown_hover(x, y, property_panel);
        let underlay_cleared = over_dropdown && self.clear_hover_under_dropdown_overlay(false);
        if underlay_cleared || over_dropdown {
            return true;
        }
        if over_property_dropdown {
            // Property dropdowns are painted after the inspector body.  Their
            // footprint may overlap a button in the next section, so clear the
            // body hover instead of leaving the previously hovered action lit
            // beneath the popup.  Preserve the popup's own row hover.
            self.clear_hover_under_dropdown_overlay(true);
            return true;
        }
        let over_property_image_overlay = property_panel.is_some_and(|panel| {
            (self.editor_state.editor_ui.image_fill_popover_open
                && panel.image_fill_popover_contains(property_rect, point))
                || ((self.editor_state.editor_ui.image_panel.search_open
                    || self.editor_state.editor_ui.image_panel.generate_open)
                    && panel.image_popovers_contain(property_rect, point))
        });
        if over_property_image_overlay {
            self.clear_chat_and_lower_hover();
            return true;
        }
        if dropdown_changed {
            if chat_or_picker_owns_point {
                *upper_hover_changed = true;
            } else {
                return true;
            }
        }
        false
    }

    /// Collaboration is below path/layer menus and top-most floating panels,
    /// but above the property/status/chat/canvas layers handled afterward.
    pub(in crate::widget_host) fn apply_collab_panel_cursor_move(
        &mut self,
        x: f32,
        y: f32,
        chat_or_picker_owns_point: bool,
        upper_hover_changed: &mut bool,
    ) -> bool {
        use op_editor_ui::widgets::floating_panel_hover_flow::{
            self as panel_hover, FloatingHoverOutcome,
        };
        if !self.editor_state.editor_ui.collab.panel.open {
            return false;
        }
        let point = Point2D::new(x, y);
        let Some((panel_rect, _)) = self.collab_panel_probe_at(point) else {
            return false;
        };
        let Some(outcome) =
            panel_hover::hover_collab_panel(&mut self.editor_state, panel_rect, point)
        else {
            return false;
        };
        match outcome {
            FloatingHoverOutcome::Claimed { dirty } => {
                if dirty {
                    self.mark_dirty();
                }
                self.clear_hover_below_collab_panel();
                true
            }
            FloatingHoverOutcome::OutsideChanged => {
                self.mark_dirty();
                if chat_or_picker_owns_point {
                    *upper_hover_changed = true;
                    false
                } else {
                    true
                }
            }
            FloatingHoverOutcome::OutsideUnchanged => false,
        }
    }

    fn collab_panel_probe_at(
        &self,
        point: Point2D,
    ) -> Option<(Rect, Option<op_editor_core::CollabPanelHover>)> {
        let ui = &self.editor_state.editor_ui;
        CollabPanel::for_editor_ui(ui).map(|panel| {
            let top_bar_rect = Rect::xywh(0.0, 0.0, self.last_viewport_w, TOP_BAR_HEIGHT);
            let top_bar = TopBar::for_editor_ui(ui).with_traffic_controls(false);
            let panel_rect = panel.rect_at(
                top_bar.collaboration_chip_rect_estimated(top_bar_rect),
                Rect::xywh(0.0, 0.0, self.last_viewport_w, self.last_viewport_h),
            );
            (panel_rect, panel.hover_at(panel_rect, point))
        })
    }

    fn clear_hover_under_dropdown_overlay(
        &mut self,
        preserve_property_dropdown_hover: bool,
    ) -> bool {
        let changed = op_editor_ui::widgets::hover_clear_flow::clear_hover_under_dropdown_overlay(
            &mut self.editor_state,
            preserve_property_dropdown_hover,
        );
        if changed {
            self.mark_dirty();
        }
        changed
    }

    /// Update the file-menu / locale / shape-picker dropdown hover highlights
    /// from the cursor. At most one is open at a time; a top-most
    /// floating panel covering the point suppresses updates. Returns
    /// `true` on change. Port of the native
    /// `geometry.rs::update_dropdown_hover`.
    fn update_dropdown_hover(
        &mut self,
        x: f32,
        y: f32,
        property_panel: Option<&PropertyPanel>,
    ) -> bool {
        let point = Point2D::new(x, y);
        let over_true_topmost =
            self.over_true_topmost_panel(point, self.last_viewport_w, self.last_viewport_h);
        if over_true_topmost
            && !self.over_dropdown_overlay(x, y, self.last_viewport_w, self.last_viewport_h)
        {
            return false;
        }
        if self.editor_state.editor_ui.file_menu_open {
            self.refresh_layout_scene();
            let top_bar_rect = self.top_bar_rect(self.last_viewport_w);
            let anchor = self.top_bar().file_menu_rect_for(top_bar_rect);
            if op_editor_ui::widgets::overlay_hover_flow::update_file_menu_hover(
                &mut self.editor_state,
                anchor,
                point,
                self.wall_now_secs,
            ) {
                self.mark_dirty();
                return true;
            }
        }
        if self.editor_state.editor_ui.export_quick_menu_open {
            self.refresh_layout_scene();
            let panel = self.export_quick_menu_rect(self.last_viewport_w);
            if op_editor_ui::widgets::overlay_hover_flow::update_export_quick_menu_hover(
                &mut self.editor_state,
                panel,
                point,
            ) {
                self.mark_dirty();
                return true;
            }
        }
        if self.editor_state.editor_ui.import_menu_open {
            self.refresh_layout_scene();
            let (anchor, viewport) =
                self.import_menu_anchor(self.last_viewport_w, self.last_viewport_h);
            if op_editor_ui::widgets::overlay_hover_flow::update_import_menu_hover(
                &mut self.editor_state,
                anchor,
                viewport,
                point,
            ) {
                self.mark_dirty();
                return true;
            }
        }
        if self.editor_state.editor_ui.locale_picker.open
            && op_editor_ui::widgets::locale_picker::update_locale_picker_hover(
                &mut self.editor_state,
                self.last_viewport_w,
                point,
            )
        {
            self.mark_dirty();
            return true;
        }
        if self.editor_state.editor_ui.shape_picker.open {
            self.refresh_layout_scene();
            let panel = self.shape_picker_rect(self.last_viewport_w, self.last_viewport_h);
            if op_editor_ui::widgets::overlay_hover_flow::update_shape_picker_hover(
                &mut self.editor_state,
                panel,
                point,
            ) {
                self.mark_dirty();
                return true;
            }
        }
        let property_rect = Rect {
            origin: Point2D::new(
                self.last_viewport_w - self.editor_state.editor_ui.property_panel_width,
                TOP_BAR_HEIGHT,
            ),
            size: Point2D::new(
                self.editor_state.editor_ui.property_panel_width,
                (self.last_viewport_h - TOP_BAR_HEIGHT).max(0.0),
            ),
        };
        if let Some(panel) = property_panel {
            if self.editor_state.editor_ui.fill_type_picker.open {
                self.refresh_layout_scene();
                if op_editor_ui::widgets::overlay_hover_flow::update_fill_type_picker_hover(
                    &mut self.editor_state,
                    panel,
                    property_rect,
                    point,
                ) {
                    self.mark_dirty();
                    return true;
                }
            }
            if self.editor_state.editor_ui.compositing_picker.open {
                self.refresh_layout_scene();
                if op_editor_ui::widgets::overlay_hover_flow::update_compositing_picker_hover(
                    &mut self.editor_state,
                    panel,
                    property_rect,
                    point,
                ) {
                    self.mark_dirty();
                    return true;
                }
            }
            if self.editor_state.editor_ui.effect_add_picker_open {
                self.refresh_layout_scene();
                if op_editor_ui::widgets::overlay_hover_flow::update_effect_add_menu_hover(
                    &mut self.editor_state,
                    panel,
                    property_rect,
                    point,
                ) {
                    self.mark_dirty();
                    return true;
                }
            }
        }
        false
    }

    /// End overlay-owned drags on mouse release. The colour-picker
    /// drag drop is non-consuming (mirrors native — the release may
    /// still end other gestures); panel-header drags consume.
    pub(in crate::widget_host) fn release_overlay_drags(&mut self) -> bool {
        if self.editor_state.ui.color_picker.is_some() {
            self.editor_state.color_picker_set_drag(None);
            self.mark_dirty();
        }
        if self.design_md_drag.take().is_some() {
            // Position was updated live; release only ends the drag.
            return true;
        }
        if self.component_browser_drag.take().is_some() {
            return true;
        }
        if self.icon_picker_drag.take().is_some() {
            return true;
        }
        false
    }
}

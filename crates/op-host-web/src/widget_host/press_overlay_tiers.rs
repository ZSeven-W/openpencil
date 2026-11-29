//! Web `apply_press` tiers 1-3 — top-most overlays, the import + locale
//! dropdown tier, and the shape-picker / modal band.
//!
//! Tier 1 runs before any other hit-test: the missing-font prompt,
//! floating panels, colour picker, path-anchor menu, and layer context
//! menu own the press outright. Order within each helper is paint Z-order
//! and is load-bearing.

use super::press_ctx::PressCtx;
use super::WidgetHost;
use op_editor_ui::widgets::overlay_press_flow::{
    self, CollabPanelPressOutcome, ImportMenuPressOutcome, LocaleOverlayOutcome,
};
use op_editor_ui::widgets::press_flow::{self, OpenLayerMenuPress};
use op_editor_ui::{Point2D, Rect};

impl WidgetHost {
    pub(in crate::widget_host) fn press_topmost_overlay_tiers(
        &mut self,
        ctx: &PressCtx,
    ) -> Option<bool> {
        let point = Point2D::new(ctx.x, ctx.y);
        let (vw, vh) = (ctx.viewport_width, ctx.viewport_height);
        if let Some(panel_rect) =
            overlay_press_flow::missing_fonts_modal_rect(&self.editor_state, vw, vh)
        {
            if self.dispatch_missing_fonts_press(panel_rect, Rect::xywh(0.0, 0.0, vw, vh), point) {
                self.close_image_popovers_for_higher_overlay();
                return Some(true);
            }
        }
        if overlay_press_flow::press_topmost_notices(
            &mut self.editor_state,
            self.toast_rect,
            point,
            vw,
            vh,
            self.now_ms,
        ) {
            self.mark_dirty();
            return Some(true);
        }
        if self.dispatch_html_import_diagnostics_press(ctx.x, ctx.y, vw, vh) {
            self.close_image_popovers_for_higher_overlay();
            return Some(true);
        }
        if self.press_comment_popover(ctx.x, ctx.y) {
            return Some(true);
        }
        if self.dispatch_design_md_press(ctx.x, ctx.y, vw, vh)
            || self.dispatch_icon_picker_press(ctx.x, ctx.y, vw, vh)
        {
            self.close_image_popovers_for_higher_overlay();
            return Some(true);
        }
        if self.dispatch_scene_template_press(ctx.x, ctx.y, vw, vh) {
            return Some(true);
        }
        if self.dispatch_prompt_center_press(ctx.x, ctx.y, vw, vh) {
            self.close_image_popovers_for_higher_overlay();
            return Some(true);
        }
        if self.dispatch_component_browser_press(ctx.x, ctx.y, vw, vh) {
            self.close_image_popovers_for_higher_overlay();
            let _ = self.drain_component_browser_insert(vw, vh);
            return Some(true);
        }
        if (self.editor_state.editor_ui.agent_settings_open
            && self.dispatch_agent_settings_press(ctx.x, ctx.y, vw, vh))
            || self.dispatch_color_picker_press(ctx.x, ctx.y, vw, vh)
        {
            self.close_image_popovers_for_higher_overlay();
            return Some(true);
        }
        if self.dispatch_path_anchor_menu_press(ctx.x, ctx.y) {
            return Some(true);
        }
        if let Some(press) = press_flow::press_open_layer_context_menu(&self.editor_state, point) {
            match press {
                OpenLayerMenuPress::Action { action, target } => {
                    self.dispatch_layer_context_action(action, target);
                    self.editor_state.editor_ui.layer_context_menu = None;
                    self.mark_dirty();
                }
                OpenLayerMenuPress::Swallow => {}
                OpenLayerMenuPress::Outside => {
                    self.blur_text_inputs_on_blank_press();
                    self.editor_state.editor_ui.layer_context_menu = None;
                    self.mark_dirty();
                }
            }
            return Some(true);
        }
        None
    }

    pub(in crate::widget_host) fn press_import_locale_tiers(
        &mut self,
        ctx: &PressCtx,
    ) -> Option<bool> {
        let point = Point2D::new(ctx.x, ctx.y);
        let (vw, vh) = (ctx.viewport_width, ctx.viewport_height);
        if let Some(outcome) =
            overlay_press_flow::press_collab_panel(&mut self.editor_state, point, vw, vh, false)
        {
            match outcome {
                CollabPanelPressOutcome::InsideHandled => {}
                CollabPanelPressOutcome::CopyText(invite) => self.host_copy_text(&invite),
                CollabPanelPressOutcome::ClosedOutside => {
                    let _ = self.blur_text_inputs_on_blank_press();
                }
            }
            self.mark_dirty();
            return Some(true);
        }
        if self.editor_state.editor_ui.import_menu_open {
            let (anchor, menu_viewport) = self.import_menu_anchor(vw, vh);
            match overlay_press_flow::press_import_menu(
                &mut self.editor_state,
                anchor,
                menu_viewport,
                point,
            ) {
                ImportMenuPressOutcome::Swallow => return Some(true),
                ImportMenuPressOutcome::OpenFigma => {
                    self.apply_open_import(op_editor_core::figma_import_state::ImportSource::Figma);
                }
                ImportMenuPressOutcome::OpenHtml => {
                    self.apply_open_import(op_editor_core::figma_import_state::ImportSource::Html);
                }
                ImportMenuPressOutcome::ClosedOutside => {
                    let _ = self.blur_text_inputs_on_blank_press();
                }
            }
            self.mark_dirty();
            return Some(true);
        }
        self.press_locale_picker_overlay(ctx.x, ctx.y, vw)
    }

    pub(in crate::widget_host) fn press_locale_picker_overlay(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
    ) -> Option<bool> {
        if !self.editor_state.editor_ui.locale_picker.open {
            return None;
        }
        let panel_rect = self.locale_picker_rect(viewport_width);
        match overlay_press_flow::press_locale_picker_overlay(
            &mut self.editor_state,
            panel_rect,
            Point2D::new(x, y),
        ) {
            LocaleOverlayOutcome::Inactive => None,
            LocaleOverlayOutcome::Swallow => Some(true),
            LocaleOverlayOutcome::Selected => {
                self.mark_dirty();
                Some(true)
            }
            LocaleOverlayOutcome::ClosedOutside => {
                self.blur_text_inputs_on_blank_press();
                self.mark_dirty();
                Some(true)
            }
        }
    }

    pub(in crate::widget_host) fn press_menu_modal_tiers(
        &mut self,
        ctx: &PressCtx,
    ) -> Option<bool> {
        let point = Point2D::new(ctx.x, ctx.y);
        let (vw, vh) = (ctx.viewport_width, ctx.viewport_height);
        if self.dispatch_shape_picker_press(ctx.x, ctx.y, vw, vh) {
            return Some(true);
        }
        if self.editor_state.editor_ui.file_menu_open {
            self.close_image_popovers_for_higher_overlay();
            self.dispatch_file_menu_press(ctx.x, ctx.y, vw);
            return Some(true);
        }
        if self.editor_state.editor_ui.export_quick_menu_open {
            self.close_image_popovers_for_higher_overlay();
            self.dispatch_export_quick_menu_press(ctx.x, ctx.y, vw);
            return Some(true);
        }
        if self.editor_state.editor_ui.slides_panel.export_menu_open
            && self.slides_panel_press(ctx.x, ctx.y, vw, vh)
        {
            return Some(true);
        }
        if let Some(needs_blur) =
            overlay_press_flow::press_export_dialog_overlay(&mut self.editor_state, point, vw, vh)
        {
            self.close_image_popovers_for_higher_overlay();
            if needs_blur {
                self.blur_text_inputs_on_blank_press();
            }
            self.mark_dirty();
            return Some(true);
        }
        if self.editor_state.editor_ui.figma_import_open {
            self.close_image_popovers_for_higher_overlay();
            self.dispatch_figma_import_press(ctx.x, ctx.y, vw, vh);
            return Some(true);
        }
        if self.editor_state.editor_ui.account_ui_available
            && self.editor_state.editor_ui.login_modal_open
        {
            self.close_image_popovers_for_higher_overlay();
            self.dispatch_login_modal_press(ctx.x, ctx.y, vw, vh);
            return Some(true);
        }
        if self.editor_state.editor_ui.account_ui_available
            && self.editor_state.editor_ui.account_menu_open
        {
            self.close_image_popovers_for_higher_overlay();
            self.dispatch_account_menu_press(ctx.x, ctx.y, vw, vh);
            return Some(true);
        }
        None
    }
}

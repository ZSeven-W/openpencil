//! `apply_press` tiers 1-2 — the top-most modal / overlay surfaces and the
//! menu + modal dropdown tier.
//!
//! Tier 1 runs before ANY other hit-test: a missing-font prompt, floating
//! panel, colour picker, modal Git popover, or an open context menu owns
//! the press outright. Tier 2 is the dropdown/modal band (shape picker,
//! file menu, export / figma / login / account, import, locale).
//!
//! Order within each helper is paint Z-order and is load-bearing.

use super::press_ctx::PressCtx;
use super::WidgetHostNative;
use op_editor_ui::widgets::host_panel_bridge::OverlayTiersHostExt;

impl WidgetHostNative {
    /// `None` — no top-most overlay claimed the press.
    pub(in crate::widget_host) fn press_topmost_overlay_tiers(
        &mut self,
        ctx: &PressCtx,
    ) -> Option<bool> {
        if self.preview_slideshow_active() && self.editor_state.editor_ui.touch_chrome() {
            return None;
        }
        self.press_topmost_overlay_tiers_shared(
            ctx.x,
            ctx.y,
            ctx.viewport_width,
            ctx.viewport_height,
        )
    }

    pub(in crate::widget_host) fn press_menu_modal_tiers(
        &mut self,
        ctx: &PressCtx,
    ) -> Option<bool> {
        if self.preview_slideshow_active() && self.editor_state.editor_ui.touch_chrome() {
            return None;
        }
        let (x, y, vw, vh) = (ctx.x, ctx.y, ctx.viewport_width, ctx.viewport_height);
        self.press_collab_overlay_tier(x, y, vw, vh)
            .or_else(|| self.press_modal_menus_tier(x, y, vw, vh))
            .or_else(|| self.press_import_menu_tier(x, y, vw, vh))
            .or_else(|| self.press_locale_picker_overlay(x, y, vw))
    }
}

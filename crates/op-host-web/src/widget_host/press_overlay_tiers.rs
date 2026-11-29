//! Web `apply_press` tiers 1-3 — top-most overlays, the import + locale
//! dropdown tier, and the shape-picker / modal band.
//!
//! Tier 1 runs before any other hit-test: the missing-font prompt,
//! floating panels, colour picker, path-anchor menu, and layer context
//! menu own the press outright. Order within each helper is paint Z-order
//! and is load-bearing.

use super::press_ctx::PressCtx;
use super::WidgetHost;
use op_editor_ui::widgets::host_panel_bridge::OverlayTiersHostExt;

impl WidgetHost {
    pub(in crate::widget_host) fn press_topmost_overlay_tiers(
        &mut self,
        ctx: &PressCtx,
    ) -> Option<bool> {
        self.press_topmost_overlay_tiers_shared(
            ctx.x,
            ctx.y,
            ctx.viewport_width,
            ctx.viewport_height,
        )
    }

    pub(in crate::widget_host) fn press_import_locale_tiers(
        &mut self,
        ctx: &PressCtx,
    ) -> Option<bool> {
        let (x, y, vw, vh) = (ctx.x, ctx.y, ctx.viewport_width, ctx.viewport_height);
        self.press_collab_overlay_tier(x, y, vw, vh)
            .or_else(|| self.press_import_menu_tier(x, y, vw, vh))
            .or_else(|| self.press_locale_picker_overlay(x, y, vw))
    }

    pub(in crate::widget_host) fn press_menu_modal_tiers(
        &mut self,
        ctx: &PressCtx,
    ) -> Option<bool> {
        self.press_modal_menus_tier(ctx.x, ctx.y, ctx.viewport_width, ctx.viewport_height)
    }
}

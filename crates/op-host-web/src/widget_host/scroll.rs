//! Web wheel-scroll routing for the side panels — thin adapter over
//! `op_editor_ui::widgets::host_scroll_slides_bridge::ScrollHostExt`.

use op_editor_ui::widgets::host_scroll_slides_bridge::ScrollHostExt;
use op_editor_ui::widgets::scroll_flow;
use op_editor_ui::Point2D;

use super::WidgetHost;

impl WidgetHost {
    pub(in crate::widget_host) fn try_scroll_settings_font_picker(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !self.editor_state.editor_ui.agent_settings_open {
            return false;
        }
        let (popup, max_scroll) = {
            let panel =
                op_editor_ui::widgets::agent_settings_panel::AgentSettingsPanel::for_web_editor(
                    &self.editor_state,
                );
            let panel_rect = panel.rect(viewport_width, viewport_height);
            let Some(layout) = panel.font_picker_layout(panel_rect) else {
                return false;
            };
            (layout.popup, layout.max_scroll)
        };
        let Some(dirty) = scroll_flow::scroll_settings_font_picker(
            &mut self.editor_state,
            popup,
            max_scroll,
            Point2D::new(x, y),
            delta_y,
        ) else {
            return false;
        };
        if dirty {
            self.mark_dirty();
        }
        true
    }

    pub(in crate::widget_host) fn try_scroll_variables_panel(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.try_scroll_variables_panel_shared(x, y, delta_y, viewport_width, viewport_height)
    }

    pub(in crate::widget_host) fn try_scroll_locale_picker(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
    ) -> bool {
        self.try_scroll_locale_picker_shared(x, y, delta_y, viewport_width)
    }

    pub(in crate::widget_host) fn try_scroll_design_md_panel(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.try_scroll_design_md_panel_shared(x, y, delta_y, viewport_width, viewport_height)
    }

    pub(in crate::widget_host) fn try_scroll_icon_picker(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.try_scroll_icon_picker_shared(x, y, delta_y, viewport_width, viewport_height)
    }

    pub(in crate::widget_host) fn try_scroll_scene_template_center(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.try_scroll_scene_template_center_shared(x, y, delta_y, viewport_width, viewport_height)
    }

    pub(in crate::widget_host) fn try_scroll_prompt_center(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.try_scroll_prompt_center_shared(x, y, delta_y, viewport_width, viewport_height)
    }

    pub(in crate::widget_host) fn try_scroll_property_panel(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.try_scroll_property_panel_2d_shared(
            x,
            y,
            0.0,
            delta_y,
            viewport_width,
            viewport_height,
        )
    }

    pub(in crate::widget_host) fn try_scroll_property_panel_2d(
        &mut self,
        x: f32,
        y: f32,
        delta_x: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.try_scroll_property_panel_2d_shared(
            x,
            y,
            delta_x,
            delta_y,
            viewport_width,
            viewport_height,
        )
    }

    pub(in crate::widget_host) fn try_scroll_layer_panel(
        &mut self,
        x: f32,
        y: f32,
        delta_x: f32,
        delta_y: f32,
        viewport_height: f32,
    ) -> bool {
        let vw = self.last_viewport_w;
        self.try_scroll_layer_panel_shared(x, y, delta_x, delta_y, vw, viewport_height)
    }

    pub(in crate::widget_host) fn scroll_layer_panel_selection_into_view(
        &mut self,
        viewport_height: f32,
    ) -> bool {
        let rect = self.layer_panel_rect(viewport_height);
        let panel = self.layer_panel();
        if !scroll_flow::reveal_layer_panel_selection(&mut self.editor_state, &panel, rect) {
            return false;
        }
        self.mark_dirty();
        true
    }
}

//! Image-node property dispatch for the web host.
//!
//! The state machine is shared with the native host in
//! `op_editor_core::host_image_panel_transitions`; what stays here is
//! the platform glue — popover-input selection drag, chrome-input blur,
//! the property-focus commit, and the layout-scene-backed hit-test.
//! Actual network / file IO is drained by the web shell outside this
//! dispatch layer.

use super::WidgetHost;
use op_editor_core::host_image_panel_transitions as image_ops;
use op_editor_ui::widgets::image_panel_flow::{
    self as panel_flow, ImagePanelKeyOp, ImagePopoverPressOutcome,
};
use op_editor_ui::Point2D;

impl WidgetHost {
    pub(in crate::widget_host) fn toggle_image_search_popover(&mut self) {
        self.toggle_web_image_popover(false);
    }

    pub(in crate::widget_host) fn toggle_image_generate_popover(&mut self) {
        self.toggle_web_image_popover(true);
    }

    fn toggle_web_image_popover(&mut self, generate: bool) {
        let opening = if generate {
            !self.editor_state.editor_ui.image_panel.generate_open
        } else {
            !self.editor_state.editor_ui.image_panel.search_open
        };
        let seed = image_ops::selected_image_seed(&self.editor_state, generate);
        self.clear_image_input_selection_drag();
        if opening {
            self.blur_text_inputs_on_blank_press();
        }
        if generate {
            image_ops::apply_image_generate_toggle(
                &mut self.editor_state,
                opening,
                seed,
                self.now_ms,
            );
        } else {
            image_ops::apply_image_search_toggle(
                &mut self.editor_state,
                opening,
                seed,
                self.now_ms,
            );
        }
        self.commit_image_tile_scale_focus_if_any();
        image_ops::close_other_property_popovers_for_image(&mut self.editor_state.editor_ui);
    }

    pub(in crate::widget_host) fn run_image_search(&mut self) {
        image_ops::run_image_search(&mut self.editor_state);
    }

    pub(in crate::widget_host) fn select_image_search_result(&mut self, index: usize) {
        if let Some(url) = image_ops::image_search_result_url(&self.editor_state, index) {
            self.write_selected_image_src(&url);
            self.clear_image_input_selection_drag();
            self.editor_state.editor_ui.image_panel.close_popovers();
        }
    }

    pub(in crate::widget_host) fn run_image_generate(&mut self) {
        image_ops::run_image_generate(&mut self.editor_state);
    }

    pub(in crate::widget_host) fn apply_generated_image(&mut self) {
        if let Some(url) = image_ops::generated_preview_url(&self.editor_state) {
            self.write_selected_image_src(&url);
            self.clear_image_input_selection_drag();
            self.editor_state.editor_ui.image_panel.close_popovers();
        }
    }

    pub(in crate::widget_host) fn retry_image_generate(&mut self) {
        image_ops::retry_image_generate(&mut self.editor_state);
    }

    pub(in crate::widget_host) fn open_image_gen_settings(&mut self) {
        self.clear_image_input_selection_drag();
        image_ops::open_image_gen_settings(&mut self.editor_state);
    }

    pub(in crate::widget_host) fn write_selected_image_src(&mut self, src: &str) {
        if image_ops::write_selected_image_src(&mut self.editor_state, src) {
            self.mark_dirty();
        }
    }

    fn dispatch_web_image_key(&mut self, op: ImagePanelKeyOp) -> bool {
        let effect = panel_flow::apply_key_op(&mut self.editor_state, op, self.now_ms);
        if effect.changed {
            self.mark_dirty();
        }
        effect.consumed
    }

    pub(in crate::widget_host) fn apply_image_panel_text(&mut self, c: char) -> bool {
        self.dispatch_web_image_key(ImagePanelKeyOp::Text(c))
    }

    pub(in crate::widget_host) fn apply_image_panel_backspace(&mut self) -> bool {
        self.dispatch_web_image_key(ImagePanelKeyOp::Backspace)
    }

    pub(in crate::widget_host) fn apply_image_panel_delete(&mut self) -> bool {
        self.dispatch_web_image_key(ImagePanelKeyOp::Delete)
    }

    pub fn apply_image_panel_caret(&mut self, forward: bool, extend: bool) -> bool {
        self.dispatch_web_image_key(ImagePanelKeyOp::Caret { forward, extend })
    }

    pub fn apply_image_panel_edge(&mut self, end: bool, extend: bool) -> bool {
        self.dispatch_web_image_key(ImagePanelKeyOp::Edge { end, extend })
    }

    pub(in crate::widget_host) fn apply_image_panel_select_all(&mut self) -> bool {
        self.dispatch_web_image_key(ImagePanelKeyOp::SelectAll)
    }

    pub(in crate::widget_host) fn apply_image_panel_send(&mut self) -> bool {
        let (consumed, dirty) = panel_flow::apply_send(&mut self.editor_state);
        if dirty {
            self.mark_dirty();
        }
        consumed
    }

    pub(in crate::widget_host) fn close_image_popovers_for_higher_overlay(&mut self) -> bool {
        self.clear_image_input_selection_drag();
        if self.editor_state.editor_ui.image_fill_popover_open {
            self.commit_image_tile_scale_focus_if_any();
        }
        let changed = image_ops::close_image_popovers_for_higher_overlay(&mut self.editor_state);
        if changed {
            self.mark_dirty();
        }
        changed
    }

    pub(in crate::widget_host) fn dismiss_image_popovers_on_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !panel_flow::popovers_open(&self.editor_state) {
            return false;
        }
        self.refresh_layout_scene();
        let rect = op_editor_ui::widgets::press_flow::property_panel_rect(
            &self.editor_state,
            viewport_width,
            viewport_height,
        );
        match panel_flow::press_open_popovers(
            &mut self.editor_state,
            self.image_input_geometry.as_ref(),
            rect,
            Point2D::new(x, y),
        ) {
            ImagePopoverPressOutcome::PropertyAction(action) => self.apply_property_action(action),
            ImagePopoverPressOutcome::BeginInputDrag { kind, offset } => {
                self.begin_image_input_selection_drag(kind, offset);
            }
            ImagePopoverPressOutcome::Swallow => {}
            ImagePopoverPressOutcome::Dismissed => {
                self.clear_image_input_selection_drag();
                self.mark_dirty();
            }
        }
        true
    }
}

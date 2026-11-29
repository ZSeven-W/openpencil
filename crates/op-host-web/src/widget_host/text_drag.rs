//! Text-offset probes and text-selection drag moves — web host adapter over
//! `op_editor_ui::widgets::host_input_flow`.

use super::*;
use op_editor_ui::widgets::host_input_flow as input_flow;

impl WidgetHost {
    pub(in crate::widget_host) fn code_text_offset_at_screen(
        &self,
        x: f32,
        y: f32,
    ) -> Option<usize> {
        if !self.editor_state.property_panel_visible()
            || !matches!(
                self.editor_state.editor_ui.property_tab,
                op_editor_core::PropertyTab::Code
            )
        {
            return None;
        }
        let pw = self.editor_state.editor_ui.property_panel_width;
        let panel_x = self.last_viewport_w - pw;
        if x < panel_x || x > self.last_viewport_w {
            return None;
        }
        let panel_rect = Rect {
            origin: Point2D::new(panel_x, TOP_BAR_HEIGHT),
            size: Point2D::new(pw, (self.last_viewport_h - TOP_BAR_HEIGHT).max(0.0)),
        };
        op_editor_ui::widgets::PropertyPanel::for_selection(&self.editor_state)?
            .code_text_offset_at(panel_rect, Point2D::new(x, y))
    }

    pub(in crate::widget_host) fn apply_code_selection_drag_cursor_move(
        &mut self,
        x: f32,
        y: f32,
    ) -> bool {
        let Some(anchor) = self.code_selection_drag.map(|drag| drag.anchor) else {
            return false;
        };
        let focus = self.code_text_offset_at_screen(x, y);
        if input_flow::apply_code_selection_drag_focus(&mut self.editor_state, anchor, focus) {
            self.mark_dirty();
        }
        true
    }

    fn chat_transcript_text_offset_at_screen(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        let chat_rect = self.ai_chat_rect(self.last_viewport_w, self.last_viewport_h)?;
        input_flow::probe_chat_transcript_offset(
            &self.editor_state,
            chat_rect,
            self.chat_panel_owner,
            self.now_ms,
            Point2D::new(x, y),
        )
    }

    fn chat_input_text_offset_at_screen(&self, x: f32, y: f32) -> Option<usize> {
        let chat_rect = self.ai_chat_rect(self.last_viewport_w, self.last_viewport_h)?;
        input_flow::probe_chat_input_offset(
            &self.editor_state,
            chat_rect,
            self.chat_panel_owner,
            self.now_ms,
            Point2D::new(x, y),
        )
    }

    pub(in crate::widget_host) fn apply_chat_input_selection_drag_cursor_move(
        &mut self,
        x: f32,
        y: f32,
    ) -> bool {
        let Some(drag) = self.chat_input_selection_drag else {
            return false;
        };
        let focus = self.chat_input_text_offset_at_screen(x, y);
        if input_flow::apply_chat_input_drag_focus(
            &mut self.editor_state,
            drag.anchor,
            focus,
            self.now_ms,
        ) {
            self.mark_dirty();
        }
        true
    }

    pub(in crate::widget_host) fn apply_chat_text_selection_drag_cursor_move(
        &mut self,
        x: f32,
        y: f32,
    ) -> bool {
        let Some(drag) = self.chat_text_selection_drag else {
            return false;
        };
        let hit = self.chat_transcript_text_offset_at_screen(x, y);
        if input_flow::apply_chat_transcript_drag_focus(
            &mut self.editor_state,
            drag.message_index,
            drag.anchor,
            hit,
        ) {
            self.mark_dirty();
        }
        true
    }
}

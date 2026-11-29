//! VariablesPanel row-cell presses on the web host — thin adapter over
//! `op_editor_ui::widgets::variables_row_flow`.

use super::WidgetHost;
use op_editor_ui::widgets::variables_row_flow as row_flow;

impl WidgetHost {
    pub(in crate::widget_host) fn press_variable_color_swatch(
        &mut self,
        idx: usize,
        variant: usize,
        x: f32,
        y: f32,
    ) -> bool {
        if row_flow::variable_at(&self.editor_state, idx).is_some() {
            self.commit_property_focus_if_any();
            self.commit_variable_row_focus_if_any();
            row_flow::press_color_swatch(&mut self.editor_state, idx, variant, x, y, |_| {});
            self.mark_dirty();
        }
        true
    }

    pub(in crate::widget_host) fn toggle_variable_row_menu(&mut self, idx: usize) -> bool {
        self.commit_property_focus_if_any();
        self.commit_variables_panel_header_focus_if_any();
        self.commit_variable_row_focus_if_any();
        row_flow::toggle_row_menu(&mut self.editor_state, idx, |_| {});
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn start_variable_row_rename(&mut self, idx: usize) -> bool {
        if row_flow::variable_at(&self.editor_state, idx).is_some() {
            self.commit_property_focus_if_any();
            self.commit_variables_panel_header_focus_if_any();
            self.commit_variable_row_focus_if_any();
        }
        row_flow::start_row_rename(&mut self.editor_state, idx, self.now_ms, |_| {});
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn delete_variable_row(&mut self, idx: usize) -> bool {
        if row_flow::variable_at(&self.editor_state, idx).is_some() {
            self.commit_variables_panel_header_focus_if_any();
        }
        row_flow::delete_row(&mut self.editor_state, idx, |_| {});
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn press_variable_name_cell(&mut self, idx: usize) -> bool {
        let is_double = matches!(
            self.editor_state.editor_ui.last_variable_name_click,
            Some((prev, t)) if prev == idx && self.now_ms.saturating_sub(t) < 400
        );
        if is_double {
            self.commit_property_focus_if_any();
            self.commit_variable_row_focus_if_any();
        }
        row_flow::press_name_cell(&mut self.editor_state, idx, self.now_ms, |_| {});
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn press_variable_row(
        &mut self,
        idx: usize,
        x: f32,
        y: f32,
    ) -> bool {
        if let Some((_, kind)) = row_flow::variable_at(&self.editor_state, idx) {
            self.commit_property_focus_if_any();
            if matches!(
                kind,
                jian_ops_schema::variable::VariableKind::Number
                    | jian_ops_schema::variable::VariableKind::String
            ) {
                self.commit_variable_row_focus_if_any();
            }
            row_flow::press_row(
                &mut self.editor_state,
                idx,
                x,
                y,
                self.now_ms,
                |_| {},
                |_| {},
            );
            self.mark_dirty();
        }
        true
    }

    pub(in crate::widget_host) fn press_variable_value_cell(
        &mut self,
        idx: usize,
        variant: usize,
        x: f32,
        y: f32,
    ) -> bool {
        if let Some((_, kind)) = row_flow::variable_at(&self.editor_state, idx) {
            self.commit_property_focus_if_any();
            if !matches!(kind, jian_ops_schema::variable::VariableKind::Boolean) {
                self.commit_variable_row_focus_if_any();
            }
            row_flow::press_value_cell(
                &mut self.editor_state,
                idx,
                variant,
                op_editor_ui::Point2D::new(x, y),
                self.now_ms,
                |_| {},
                |_| {},
            );
            self.mark_dirty();
        }
        true
    }
}

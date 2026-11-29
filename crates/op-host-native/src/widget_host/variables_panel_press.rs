//! Floating VariablesPanel press dispatch — thin native adapter over
//! `op_editor_ui::widgets::variables_panel_flow`.

use super::WidgetHostNative;
use jian_ops_schema::variable::{VariableKind, VariableScalar};
use op_editor_core::host_variables_transitions as vars_flow;
use op_editor_ui::widgets::variables_panel::VariablesPanel;
use op_editor_ui::widgets::variables_panel_flow::{self, VariablesPanelDispatch};
use op_editor_ui::Point2D;

impl WidgetHostNative {
    pub(in crate::widget_host) fn dispatch_variables_panel_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !self.editor_state.editor_ui.variables_panel_open {
            return false;
        }
        let Some(vars_rect) = self.variables_panel_rect(viewport_width, viewport_height) else {
            return false;
        };
        let point = Point2D::new(x, y);
        if !vars_rect.contains(point) {
            return false;
        }
        let vars = VariablesPanel::for_editor(&self.editor_state);
        let Some(hit) = vars.hit_test(vars_rect, point) else {
            self.blur_text_inputs_on_blank_press();
            self.close_variable_menus();
            self.mark_dirty();
            return true;
        };
        self.editor_state.editor_ui.pressed_button = vars
            .hover_at(vars_rect, point)
            .map(op_editor_core::ButtonPressTarget::VariablesPanel);
        self.commit_property_focus_if_any();
        if variables_panel_flow::is_edit_intent(&hit)
            && !self.collab_allows_document_mutation(
                op_editor_core::CollabDocumentMutation::Unsupported(
                    op_editor_core::CollabUnsupportedFeature::VariablesThemes,
                ),
            )
        {
            self.close_variable_menus();
            return true;
        }
        match variables_panel_flow::apply_hit(&mut self.editor_state, hit, self.now_ms) {
            VariablesPanelDispatch::Handled => {
                self.mark_dirty();
                true
            }
            VariablesPanelDispatch::StartResize(edge) => {
                self.variables_resize = Some(edge);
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
            } => self.add_variable(base, kind, default),
            VariablesPanelDispatch::PressNameCell(idx) => self.press_variable_name_cell(idx),
            VariablesPanelDispatch::PressValueCell { row, variant } => {
                self.press_variable_value_cell(row, variant, x, y)
            }
            VariablesPanelDispatch::PressRow(idx) => self.press_variable_row(idx, x, y),
        }
    }

    fn add_variable(&mut self, base: &str, kind: VariableKind, default: VariableScalar) -> bool {
        if !self.collab_allows_variables_mutation() {
            return true;
        }
        vars_flow::add_variable(&mut self.editor_state, base, kind, default, self.now_ms);
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn close_variable_menus(&mut self) {
        vars_flow::close_variable_menus(&mut self.editor_state.editor_ui);
    }
}

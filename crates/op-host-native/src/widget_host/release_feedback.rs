//! Shared pressed-state release commits for native pointer release.

use super::WidgetHostNative;
use op_editor_core::ButtonPressTarget;
use op_editor_ui::widgets::host_scene_home_flow::HostInteractionExt;

impl WidgetHostNative {
    pub(in crate::widget_host) fn release_pressed_feedback(&mut self) -> bool {
        let (released, pressed_button, tracked_picker_pressed) =
            op_editor_ui::widgets::host_input_flow::take_pressed_feedback(&mut self.editor_state);
        self.commit_deferred_pressed_button(pressed_button);
        self.commit_deferred_tracked_picker(tracked_picker_pressed);
        if released {
            self.mark_dirty();
        }
        released
    }

    fn commit_deferred_pressed_button(&mut self, pressed: Option<ButtonPressTarget>) {
        self.commit_deferred_pressed_button_shared(pressed, true);
    }

    fn commit_deferred_tracked_picker(&mut self, pressed: Option<usize>) {
        let Some(index) = pressed else {
            return;
        };
        let panel = &mut self.editor_state.editor_ui.git_panel;
        if index < panel.candidate_files.len() {
            panel.tracked_picker_selected = Some(index);
            panel.tracked_picker.hover = Some(index);
        }
    }
}

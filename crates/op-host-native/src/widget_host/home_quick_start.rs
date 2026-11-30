//! Home's one-click start: 开始设计 on an empty box (or on the unchanged
//! example) opens the task's example as an instant template draft in the
//! generation workspace, then — when a model can answer — refines those
//! same boards toward the example brief.

use super::WidgetHostNative;
use op_editor_core::scene_template_append::template_boards;
use op_editor_core::scene_template_catalog::{scene_template_by_id, scene_template_document};
use op_editor_core::HomeSendMode;
use op_editor_ui::widgets::studio_home_flow as home_flow;

impl WidgetHostNative {
    pub(in crate::widget_host) fn home_send(&mut self) -> bool {
        if self.editor_state.editor_ui.home.references_open {
            return false;
        }
        self.clear_reader_open_intent();
        use op_editor_ui::widgets::host_residual_bridge::HostResidualExt;
        let Some(res) = self.resolve_home_send_mode_shared() else {
            return false;
        };
        let (mode, example) = match res {
            Ok(pair) => pair,
            Err(handled) => return handled,
        };
        match mode {
            HomeSendMode::Connect => true,
            HomeSendMode::Start => self.queue_home_send(),
            HomeSendMode::UseExample => self.start_home_from_example(&example),
            HomeSendMode::ImportSite => self.home_site_import_press(),
        }
    }

    pub(in crate::widget_host) fn home_draft_uses_example(&self) -> bool {
        home_flow::home_draft_uses_example(&self.editor_state, self.now_ms)
    }

    fn start_home_from_example(&mut self, example: &str) -> bool {
        self.editor_state.editor_ui.home.set_draft(example);
        if let Some(template) = self.editor_state.editor_ui.home.example_draft_template() {
            if self.open_home_template_draft(template) {
                return true;
            }
        }
        if !self.editor_state.has_usable_chat_agent() {
            self.editor_state.editor_ui.home.connect_card_open = true;
            return true;
        }
        self.queue_home_send()
    }

    pub(in crate::widget_host) fn open_home_template_draft(
        &mut self,
        template_id: &'static str,
    ) -> bool {
        let Some(mut boards) = scene_template_document(template_id)
            .and_then(|source| template_boards(source, template_id))
        else {
            return false;
        };
        let home = &self.editor_state.editor_ui.home;
        op_editor_core::prepare_home_example_boards(home.task, home.task_draft(), &mut boards);
        if !op_editor_core::blank_starter::active_page_is_blank_starter(&self.editor_state)
            && !self.start_fresh_document_for_home()
        {
            return false;
        }
        let mut next = self.editor_state.clone();
        if !next.adopt_template_boards(boards) {
            return false;
        }
        next.editor_ui.scenario = scene_template_by_id(template_id).map(|template| template.scene);
        next.clear_selection();
        if self.install_home_template_draft_state(next, true).is_err() {
            return false;
        }
        self.apply_staged_home_brand();

        use op_editor_ui::widgets::host_scene_home_flow::HostInteractionExt;
        self.finish_home_template_draft_shared(template_id);
        true
    }

    pub(in crate::widget_host) fn queue_draft_refine(&mut self) -> bool {
        let Some(brief) = home_flow::prepare_draft_refine_chat(&mut self.editor_state, self.now_ms)
        else {
            return false;
        };
        let sent = self.editor_state.chat.begin_send_showing(&brief);
        self.editor_state.chat.focused = false;
        self.mark_dirty();
        sent
    }

    pub(in crate::widget_host) fn run_workspace_draft_action(&mut self) {
        if op_editor_ui::widgets::host_keyboard_flow::run_workspace_draft_action_shared(
            &mut self.editor_state,
        ) {
            self.queue_draft_refine();
        }
    }
}

#[cfg(test)]
#[path = "home_quick_start_tests.rs"]
mod tests;

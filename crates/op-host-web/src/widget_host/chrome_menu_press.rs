//! TopBar chrome-overlay press dispatch for the web `WidgetHost` —
//! thin adapter over `op_editor_ui::widgets::chrome_menu_flow`.

use super::WidgetHost;
use op_editor_ui::widgets::chrome_menu_flow::{
    self, ExportQuickMenuOutcome, FigmaImportPressOutcome, FileMenuPressOutcome,
};
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::Point2D;

impl WidgetHost {
    /// File-menu press dispatcher.
    pub(in crate::widget_host) fn dispatch_file_menu_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
    ) {
        self.refresh_layout_scene();
        let top_bar_rect = self.top_bar_rect(viewport_width);
        let anchor = self.top_bar().file_menu_rect_for(top_bar_rect);
        match chrome_menu_flow::press_file_menu(
            &mut self.editor_state,
            anchor,
            Point2D::new(x, y),
            self.wall_now_secs,
        ) {
            FileMenuPressOutcome::Swallow => {}
            FileMenuPressOutcome::ClosedOutside => {
                let _ = self.blur_text_inputs_on_blank_press();
                self.mark_dirty();
            }
            FileMenuPressOutcome::Selected(choice) => {
                chrome_menu_flow::apply_file_menu_choice(
                    &mut self.editor_state,
                    choice,
                    self.now_ms,
                    false,
                );
                self.mark_dirty();
            }
        }
    }

    /// Export quick-menu press dispatcher.
    pub(in crate::widget_host) fn dispatch_export_quick_menu_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
    ) {
        self.refresh_layout_scene();
        let panel_rect = self.export_quick_menu_rect(viewport_width);
        match chrome_menu_flow::press_export_quick_menu(
            &mut self.editor_state,
            panel_rect,
            Point2D::new(x, y),
        ) {
            ExportQuickMenuOutcome::Swallow => {}
            ExportQuickMenuOutcome::Applied => self.mark_dirty(),
            ExportQuickMenuOutcome::ClosedOutside => {
                let _ = self.blur_text_inputs_on_blank_press();
                self.mark_dirty();
            }
        }
    }

    /// Figma-import-modal press dispatcher.
    pub(in crate::widget_host) fn dispatch_figma_import_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        match chrome_menu_flow::press_figma_import_modal(
            &mut self.editor_state,
            Point2D::new(x, y),
            viewport_w,
            viewport_h,
        ) {
            FigmaImportPressOutcome::Closed => {}
            FigmaImportPressOutcome::ClosedOutside | FigmaImportPressOutcome::BlurInside => {
                let _ = self.blur_text_inputs_on_blank_press();
            }
            FigmaImportPressOutcome::QueueAction(action) => {
                chrome_menu_flow::apply_figma_import_action(&mut self.editor_state, action);
            }
        }
        self.mark_dirty();
    }
}

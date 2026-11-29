//! Select-tool path-anchor context-menu and drag dispatch on the web host —
//! thin adapter over `op_editor_ui::widgets::pen_press_flow`.

use super::WidgetHost;
use op_editor_ui::widgets::pen_press_flow::{
    self, OpenPathAnchorMenuOutcome, PathAnchorMenuPressOutcome,
};
use op_editor_ui::Point2D;

impl WidgetHost {
    pub(in crate::widget_host) fn try_path_anchor_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let Some((node_id, anchor_index, target)) =
            self.path_anchor_hit(x, y, viewport_w, viewport_h)
        else {
            return false;
        };
        self.path_anchor_drag = Some(pen_press_flow::begin_path_anchor_drag(
            &self.editor_state,
            &self.layout_scene,
            &node_id,
            anchor_index,
            target,
            Point2D::new(x, y),
            self.shift_held,
        ));
        true
    }

    pub(in crate::widget_host) fn apply_path_anchor_drag_move(&mut self, x: f32, y: f32) -> bool {
        if self.path_anchor_drag.is_none() {
            return false;
        }
        self.refresh_layout_scene();
        let Some(mut drag) = self.path_anchor_drag.take() else {
            return false;
        };
        let dirty = pen_press_flow::step_path_anchor_drag_move(
            &mut self.editor_state,
            &self.layout_scene,
            &mut drag,
            Point2D::new(x, y),
        );
        self.path_anchor_drag = Some(drag);
        if dirty {
            self.mark_dirty();
        }
        true
    }

    pub(in crate::widget_host) fn try_open_path_anchor_menu(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let point = Point2D::new(x, y);
        if !pen_press_flow::can_open_path_anchor_menu(
            &self.editor_state,
            point,
            viewport_w,
            viewport_h,
        ) {
            return false;
        }
        self.refresh_layout_scene();
        match pen_press_flow::try_open_path_anchor_menu(
            &mut self.editor_state,
            &self.layout_scene,
            point,
            viewport_w,
            viewport_h,
        ) {
            OpenPathAnchorMenuOutcome::Opened => {
                self.mark_dirty();
                true
            }
            OpenPathAnchorMenuOutcome::ClosedExisting => {
                self.mark_dirty();
                false
            }
            OpenPathAnchorMenuOutcome::Ignored => false,
        }
    }

    pub(in crate::widget_host) fn dispatch_path_anchor_menu_press(
        &mut self,
        x: f32,
        y: f32,
    ) -> bool {
        match pen_press_flow::press_path_anchor_menu(&mut self.editor_state, Point2D::new(x, y)) {
            PathAnchorMenuPressOutcome::Inactive => false,
            PathAnchorMenuPressOutcome::Swallow => true,
            PathAnchorMenuPressOutcome::ClosedOutside => {
                self.mark_dirty();
                false
            }
            PathAnchorMenuPressOutcome::Action {
                node_id,
                anchor_index,
                action,
            } => {
                pen_press_flow::apply_path_anchor_menu_action(
                    &mut self.editor_state,
                    node_id,
                    anchor_index,
                    action,
                );
                self.mark_dirty();
                true
            }
        }
    }

    pub(in crate::widget_host) fn update_path_anchor_menu_hover(&mut self, x: f32, y: f32) -> bool {
        if pen_press_flow::update_path_anchor_menu_hover(&mut self.editor_state, Point2D::new(x, y))
        {
            self.mark_dirty();
            true
        } else {
            false
        }
    }
}

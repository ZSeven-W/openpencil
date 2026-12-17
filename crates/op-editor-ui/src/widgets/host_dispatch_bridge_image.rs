//! Image-panel popover dispatch + input-selection drag host bridge, split out
//! of [`super`] to keep each file under the line cap.

use op_editor_core::host_image_panel_transitions as image_ops;
use op_editor_core::EditorState;

use crate::widgets::host_surface_bridge::EditorHostSurface;
use crate::widgets::image_panel_flow::{
    self as image_panel_flow, ImageInputDragMove, ImagePanelKeyOp, ImagePopoverPressOutcome,
};
use crate::widgets::image_popover_input_flow::{self as image_input_flow, ImageInputSelectionDrag};
use crate::widgets::property_panel_image_assets::{
    ImagePopoverInputGeometry, ImagePopoverInputKind,
};
use crate::widgets::PropertyPanelAction;
use crate::{Point2D, Rect};

/// Split mutable borrow returned by [`ImagePanelHostSurface::img_split_state_drag_geom`].
pub type ImageSplitState<'a> = (
    &'a mut EditorState,
    &'a mut Option<ImageInputSelectionDrag>,
    Option<&'a ImagePopoverInputGeometry>,
);

pub trait ImagePanelHostSurface: EditorHostSurface {
    fn img_shift_held(&self) -> bool;
    fn img_last_viewport(&self) -> (f32, f32);
    fn img_property_rect(&self, viewport_w: f32, viewport_h: f32) -> Rect;
    fn img_input_geometry(&self) -> Option<&ImagePopoverInputGeometry>;
    fn img_input_drag(&self) -> Option<ImageInputSelectionDrag>;
    fn img_input_drag_set(&mut self, drag: Option<ImageInputSelectionDrag>);
    fn img_split_state_drag_geom(&mut self) -> ImageSplitState<'_>;
    fn img_blur_text_inputs(&mut self);
    fn img_commit_tile_scale_focus(&mut self);
    fn img_apply_property_action(&mut self, action: PropertyPanelAction);
    fn img_collab_allows_external_assets(&mut self) -> bool {
        true
    }
}

pub trait ImagePanelHostExt: ImagePanelHostSurface {
    fn toggle_image_search_popover(&mut self) {
        self.toggle_image_popover_shared(false);
    }

    fn toggle_image_generate_popover(&mut self) {
        self.toggle_image_popover_shared(true);
    }

    fn toggle_image_popover_shared(&mut self, generate: bool) {
        let opening = if generate {
            !self.host_editor_state().editor_ui.image_panel.generate_open
        } else {
            !self.host_editor_state().editor_ui.image_panel.search_open
        };
        let seed = image_ops::selected_image_seed(self.host_editor_state(), generate);
        self.clear_image_input_selection_drag();
        if opening {
            self.img_blur_text_inputs();
        }
        let now_ms = self.host_now_ms();
        if generate {
            image_ops::apply_image_generate_toggle(
                self.host_editor_state_mut(),
                opening,
                seed,
                now_ms,
            );
        } else {
            image_ops::apply_image_search_toggle(
                self.host_editor_state_mut(),
                opening,
                seed,
                now_ms,
            );
        }
        self.img_commit_tile_scale_focus();
        image_ops::close_other_property_popovers_for_image(
            &mut self.host_editor_state_mut().editor_ui,
        );
    }

    fn run_image_search(&mut self) {
        image_ops::run_image_search(self.host_editor_state_mut());
    }

    fn select_image_search_result(&mut self, index: usize) {
        if let Some(url) = image_ops::image_search_result_url(self.host_editor_state(), index) {
            self.write_selected_image_src(&url);
            self.clear_image_input_selection_drag();
            self.host_editor_state_mut()
                .editor_ui
                .image_panel
                .close_popovers();
        }
    }

    fn run_image_generate(&mut self) {
        image_ops::run_image_generate(self.host_editor_state_mut());
    }

    fn apply_generated_image(&mut self) {
        if let Some(url) = image_ops::generated_preview_url(self.host_editor_state()) {
            self.write_selected_image_src(&url);
            self.clear_image_input_selection_drag();
            self.host_editor_state_mut()
                .editor_ui
                .image_panel
                .close_popovers();
        }
    }

    fn retry_image_generate(&mut self) {
        image_ops::retry_image_generate(self.host_editor_state_mut());
    }

    fn open_image_gen_settings(&mut self) {
        self.clear_image_input_selection_drag();
        image_ops::open_image_gen_settings(self.host_editor_state_mut());
    }

    fn write_selected_image_src(&mut self, src: &str) {
        if !self.img_collab_allows_external_assets() {
            return;
        }
        if image_ops::write_selected_image_src(self.host_editor_state_mut(), src) {
            self.host_mark_dirty();
        }
    }

    fn run_image_panel_key_op(&mut self, op: ImagePanelKeyOp) -> bool {
        let now_ms = self.host_now_ms();
        let effect = image_panel_flow::apply_key_op(self.host_editor_state_mut(), op, now_ms);
        if effect.changed {
            self.host_mark_dirty();
        }
        effect.consumed
    }

    fn apply_image_panel_text(&mut self, c: char) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::Text(c))
    }

    fn apply_image_panel_backspace(&mut self) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::Backspace)
    }

    fn apply_image_panel_delete(&mut self) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::Delete)
    }

    fn host_apply_image_panel_caret(&mut self, forward: bool, extend: bool) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::Caret { forward, extend })
    }

    fn host_apply_image_panel_edge(&mut self, end: bool, extend: bool) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::Edge { end, extend })
    }

    fn apply_image_panel_select_all(&mut self) -> bool {
        self.run_image_panel_key_op(ImagePanelKeyOp::SelectAll)
    }

    fn apply_image_panel_send(&mut self) -> bool {
        let (consumed, dirty) = image_panel_flow::apply_send(self.host_editor_state_mut());
        if dirty {
            self.host_mark_dirty();
        }
        consumed
    }

    fn close_image_popovers_for_higher_overlay(&mut self) -> bool {
        self.clear_image_input_selection_drag();
        if self.host_editor_state().editor_ui.image_fill_popover_open {
            self.img_commit_tile_scale_focus();
        }
        let changed =
            image_ops::close_image_popovers_for_higher_overlay(self.host_editor_state_mut());
        if changed {
            self.host_mark_dirty();
        }
        changed
    }

    fn dismiss_image_popovers_on_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !image_panel_flow::popovers_open(self.host_editor_state()) {
            return false;
        }
        self.host_refresh_layout_scene();
        let rect = self.img_property_rect(viewport_width, viewport_height);
        let outcome = {
            let (state, _, geom) = self.img_split_state_drag_geom();
            image_panel_flow::press_open_popovers(state, geom, rect, Point2D::new(x, y))
        };
        match outcome {
            ImagePopoverPressOutcome::PropertyAction(action) => {
                self.img_apply_property_action(action)
            }
            ImagePopoverPressOutcome::BeginInputDrag { kind, offset } => {
                self.begin_image_input_selection_drag(kind, offset);
            }
            ImagePopoverPressOutcome::Swallow => {}
            ImagePopoverPressOutcome::Dismissed => {
                self.clear_image_input_selection_drag();
                self.host_mark_dirty();
            }
        }
        true
    }

    fn cached_image_input_caret_rect(&self) -> Option<Rect> {
        image_input_flow::cached_caret_rect(self.host_editor_state(), self.img_input_geometry())
    }

    fn begin_image_input_selection_drag(
        &mut self,
        kind: ImagePopoverInputKind,
        offset: usize,
    ) -> bool {
        let shift = self.img_shift_held();
        let now_ms = self.host_now_ms();
        let Some(drag) = image_input_flow::begin_selection_drag(
            self.host_editor_state_mut(),
            kind,
            offset,
            shift,
            now_ms,
        ) else {
            return false;
        };
        self.img_input_drag_set(Some(drag));
        self.host_mark_dirty();
        true
    }

    fn apply_image_input_selection_drag_cursor_move(&mut self, x: f32, y: f32) -> bool {
        let Some(drag) = self.img_input_drag() else {
            return false;
        };
        let point = Point2D::new(x, y);
        let needs_refresh = image_input_flow::cached_drag_offset(
            self.host_editor_state(),
            self.img_input_geometry(),
            drag.kind,
            point,
        )
        .is_none();
        if needs_refresh {
            self.host_refresh_layout_scene();
        }
        let (vw, vh) = self.img_last_viewport();
        let rect = self.img_property_rect(vw, vh);
        let now_ms = self.host_now_ms();
        let move_res = {
            let (state, drag_slot, geom) = self.img_split_state_drag_geom();
            image_panel_flow::cursor_move_input_drag(
                state,
                drag_slot,
                geom,
                rect,
                point,
                now_ms,
                |_| {},
            )
        };
        match move_res {
            ImageInputDragMove::Handled { dirty } => {
                if dirty {
                    self.host_mark_dirty();
                }
                true
            }
            ImageInputDragMove::Inactive | ImageInputDragMove::Dropped => false,
        }
    }

    fn drag_image_input_selection_to(
        &mut self,
        drag: ImageInputSelectionDrag,
        focus: usize,
    ) -> bool {
        let now_ms = self.host_now_ms();
        let Some(changed) =
            image_input_flow::drag_selection_to(self.host_editor_state_mut(), drag, focus, now_ms)
        else {
            return false;
        };
        if changed {
            self.host_mark_dirty();
        }
        true
    }

    fn clear_image_input_selection_drag(&mut self) {
        self.img_input_drag_set(None);
    }
}

impl<T: ImagePanelHostSurface + ?Sized> ImagePanelHostExt for T {}

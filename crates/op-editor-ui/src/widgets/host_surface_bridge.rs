//! Shared host-surface bridge traits consolidating thin `WidgetHostNative` /
//! `WidgetHost` glue that previously duplicated identical wrapper methods
//! across `op-host-native` and `op-host-web`.
//!
//! Each host implements [`EditorHostSurface`] (plus the small feature-scoped
//! surface traits [`SlideshowHostSurface`] and [`ImageCropHostSurface`]) once,
//! inheriting the single-sourced dispatch, paint-delegation, and geometry
//! methods from the blanket `*Ext` traits without copying wrapper boilerplate.

use op_editor_core::host_ui_transitions as ui_shared;
use op_editor_core::html_import_diagnostics::HtmlImportDiagnostic;
use op_editor_core::{EditorState, NodeId};

use crate::layout_scene::LayoutScene;
use crate::widgets::image_crop_flow::{self as crop_flow, ImageCropDragState, ImageCropMove};
use crate::widgets::preview_slideshow_flow::{
    self as slideshow_flow, SlideshowBoardRelease, SlideshowToolbarRelease,
};
use crate::widgets::{
    comment_flow, comment_pins, comment_popover, host_canvas_geometry as canvas_geometry,
    host_overlay_geometry as overlay_geometry, html_import_diagnostics_flow as diagnostics_flow,
    PaintCx,
};
use crate::{Point2D, Rect, RenderBackend, Theme};

/// Minimal platform surface shared by `WidgetHostNative` and web `WidgetHost`.
pub trait EditorHostSurface {
    fn host_editor_state(&self) -> &EditorState;
    fn host_editor_state_mut(&mut self) -> &mut EditorState;
    fn host_layout_scene(&self) -> &LayoutScene;
    fn host_theme(&self) -> &Theme;
    fn host_now_ms(&self) -> u64;
    fn host_mark_dirty(&mut self);
    fn host_refresh_layout_scene(&mut self);
    fn host_invalidate_scene_cache(&mut self);
    /// Split mutable access to `(editor_state, layout_scene)` for flows that
    /// read the resolved scene while mutating editor state.
    fn host_state_and_scene_mut(&mut self) -> (&mut EditorState, &LayoutScene);
}

/// Blanket host methods backed purely by [`EditorHostSurface`] — comments,
/// HTML-import diagnostics overlay, settings-modal caret editing, and shared
/// overlay geometry getters.
pub trait EditorHostSurfaceExt: EditorHostSurface {
    // --- Comments ---

    fn paint_comment_pins_layer(
        &self,
        backend: &mut dyn RenderBackend,
        viewport_width: f32,
        viewport_height: f32,
    ) {
        comment_pins::paint_comment_pins(
            &mut PaintCx { backend },
            self.host_editor_state(),
            self.host_layout_scene(),
            viewport_width,
            viewport_height,
        );
    }

    fn paint_comment_popover_layer(
        &mut self,
        backend: &mut dyn RenderBackend,
        viewport_width: f32,
        viewport_height: f32,
    ) {
        let (state, scene) = self.host_state_and_scene_mut();
        comment_popover::paint_comment_popover(
            &mut PaintCx { backend },
            state,
            scene,
            viewport_width,
            viewport_height,
        );
    }

    fn press_comment_popover(&mut self, x: f32, y: f32) -> bool {
        let now_ms = self.host_now_ms();
        let press =
            comment_flow::press_popover(self.host_editor_state_mut(), Point2D::new(x, y), now_ms);
        if press.changed {
            self.host_mark_dirty();
        }
        press.consumed
    }

    fn press_comment_canvas(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let (state, scene) = self.host_state_and_scene_mut();
        let press = comment_flow::press_canvas(
            state,
            scene,
            Point2D::new(x, y),
            viewport_width,
            viewport_height,
        );
        if press.changed {
            self.host_mark_dirty();
        }
        press.consumed
    }

    fn hover_comment_popover(&mut self, x: f32, y: f32) {
        if comment_flow::hover_popover(self.host_editor_state_mut(), Point2D::new(x, y)) {
            self.host_mark_dirty();
        }
    }

    // --- HTML-import diagnostics overlay ---

    fn host_show_html_import_diagnostics(&mut self, diagnostics: Vec<HtmlImportDiagnostic>) {
        diagnostics_flow::publish(self.host_editor_state_mut(), diagnostics);
        self.host_mark_dirty();
    }

    fn dispatch_html_import_diagnostics_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !diagnostics_flow::press(
            self.host_editor_state_mut(),
            viewport_width,
            viewport_height,
            Point2D::new(x, y),
        ) {
            return false;
        }
        self.host_mark_dirty();
        true
    }

    fn try_scroll_html_import_diagnostics(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let Some(changed) = diagnostics_flow::scroll(
            self.host_editor_state_mut(),
            x,
            y,
            delta_y,
            viewport_width,
            viewport_height,
        ) else {
            return false;
        };
        if changed {
            self.host_mark_dirty();
        }
        true
    }

    fn update_html_import_diagnostics_hover(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let point = Point2D::new(x, y);
        if diagnostics_flow::hover(
            self.host_editor_state_mut(),
            viewport_width,
            viewport_height,
            point,
        ) {
            self.host_mark_dirty();
        }
        diagnostics_flow::panel_rect(self.host_editor_state(), viewport_width, viewport_height)
            .is_some_and(|rect| rect.contains(point))
    }

    fn html_import_diagnostics_rect(&self, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
        diagnostics_flow::panel_rect(self.host_editor_state(), viewport_w, viewport_h)
    }

    // --- Settings modal text/caret input ---

    fn apply_settings_text(&mut self, c: char) -> bool {
        let now_ms = self.host_now_ms();
        if ui_shared::settings_text(&mut self.host_editor_state_mut().editor_ui, c, now_ms) {
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn apply_settings_text_payload(&mut self, text: &str) -> bool {
        let now_ms = self.host_now_ms();
        if ui_shared::settings_text_payload(
            &mut self.host_editor_state_mut().editor_ui,
            text,
            now_ms,
        ) {
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn apply_settings_backspace(&mut self) -> bool {
        let now_ms = self.host_now_ms();
        if ui_shared::settings_backspace(&mut self.host_editor_state_mut().editor_ui, now_ms) {
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn apply_settings_delete_forward(&mut self) -> bool {
        let now_ms = self.host_now_ms();
        if ui_shared::settings_delete_forward(&mut self.host_editor_state_mut().editor_ui, now_ms) {
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn host_apply_settings_caret(&mut self, forward: bool) -> bool {
        let now_ms = self.host_now_ms();
        if ui_shared::settings_caret(&mut self.host_editor_state_mut().editor_ui, forward, now_ms) {
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn clear_settings_caret(&mut self) {
        self.host_editor_state_mut()
            .editor_ui
            .settings_input
            .set_text("");
    }

    // --- Shared overlay rects & zoom helpers ---

    fn status_bar_rect(&self, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
        canvas_geometry::status_bar_rect(self.host_editor_state(), viewport_w, viewport_h)
    }

    fn status_bar_zoom(&mut self, zoom_in: bool, viewport_w: f32, viewport_h: f32) {
        overlay_geometry::status_bar_zoom(
            self.host_editor_state_mut(),
            zoom_in,
            viewport_w,
            viewport_h,
        );
        self.host_mark_dirty();
    }

    fn zoom_to_fit(&mut self, viewport_w: f32, viewport_h: f32) {
        self.host_refresh_layout_scene();
        let (state, scene) = self.host_state_and_scene_mut();
        overlay_geometry::zoom_to_fit(state, scene, viewport_w, viewport_h);
        self.host_mark_dirty();
    }

    fn shape_picker_rect(&self, viewport_w: f32, viewport_h: f32) -> Rect {
        overlay_geometry::shape_picker_rect(self.host_editor_state(), viewport_w, viewport_h)
    }

    fn export_quick_menu_rect(&self, viewport_w: f32) -> Rect {
        overlay_geometry::export_quick_menu_rect(self.host_editor_state(), viewport_w)
    }

    fn design_md_panel_rect(&self, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
        overlay_geometry::design_md_panel_rect(self.host_editor_state(), viewport_w, viewport_h)
    }

    fn component_browser_panel_rect(&self, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
        overlay_geometry::component_browser_panel_rect(
            self.host_editor_state(),
            viewport_w,
            viewport_h,
        )
    }

    fn scene_template_panel_rect(&self, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
        overlay_geometry::scene_template_panel_rect(
            self.host_editor_state(),
            viewport_w,
            viewport_h,
        )
    }

    fn scene_template_scrim_rect(&self, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
        overlay_geometry::scene_template_scrim_rect(
            self.host_editor_state(),
            viewport_w,
            viewport_h,
        )
    }

    fn prompt_center_panel_rect(&self, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
        overlay_geometry::prompt_center_panel_rect(self.host_editor_state(), viewport_w, viewport_h)
    }

    fn icon_picker_panel_rect(&self, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
        overlay_geometry::icon_picker_panel_rect(self.host_editor_state(), viewport_w, viewport_h)
    }

    fn over_topmost_panel(&self, x: f32, y: f32, viewport_w: f32, viewport_h: f32) -> bool {
        overlay_geometry::over_topmost_panel(
            self.host_editor_state(),
            Point2D::new(x, y),
            viewport_w,
            viewport_h,
        )
    }

    fn over_true_topmost_panel(&self, point: Point2D, viewport_w: f32, viewport_h: f32) -> bool {
        overlay_geometry::over_true_topmost_panel(
            self.host_editor_state(),
            point,
            viewport_w,
            viewport_h,
        )
    }
    fn path_anchor_hit_shared(
        &self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<(
        String,
        usize,
        op_editor_core::host_drag_state::AnchorDragTarget,
    )> {
        canvas_geometry::path_anchor_hit(
            self.host_editor_state(),
            self.host_layout_scene(),
            x,
            y,
            viewport_w,
            viewport_h,
        )
    }

    fn press_status_bar_shared(
        &mut self,
        status_rect: Option<Rect>,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let Some(r) = status_rect else {
            return false;
        };
        use crate::widgets::floating_panel_hover_flow::{press_status_bar, StatusBarPressOutcome};
        let Some(outcome) = press_status_bar(self.host_editor_state_mut(), r, Point2D::new(x, y))
        else {
            return false;
        };
        match outcome {
            StatusBarPressOutcome::ZoomToFit => self.zoom_to_fit(viewport_w, viewport_h),
            StatusBarPressOutcome::ZoomOut => self.status_bar_zoom(false, viewport_w, viewport_h),
            StatusBarPressOutcome::ZoomIn => self.status_bar_zoom(true, viewport_w, viewport_h),
            StatusBarPressOutcome::Handled => {}
        }
        self.host_mark_dirty();
        true
    }

    fn apply_chat_vertical_caret_shared(
        &mut self,
        chat_rect: Option<Rect>,
        down: bool,
        extend: bool,
    ) -> bool {
        use crate::widgets::keyboard_shortcut_flow as ks;
        let now_ms = self.host_now_ms();
        match ks::chat_input_vertical_caret(
            self.host_editor_state_mut(),
            chat_rect,
            down,
            extend,
            now_ms,
        ) {
            ks::ChatVerticalCaretOutcome::NotFocused => false,
            ks::ChatVerticalCaretOutcome::ConsumedUnchanged => true,
            ks::ChatVerticalCaretOutcome::Moved => {
                self.host_mark_dirty();
                true
            }
        }
    }

    fn apply_prompt_center_caret_shared(&mut self, forward: bool, extend: bool) -> bool {
        let now_ms = self.host_now_ms();
        if op_editor_core::host_keyboard_transitions::prompt_center_caret(
            self.host_editor_state_mut(),
            forward,
            extend,
            now_ms,
        ) {
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn apply_scene_template_caret_shared(&mut self, forward: bool, extend: bool) -> bool {
        let now_ms = self.host_now_ms();
        if op_editor_core::host_keyboard_transitions::scene_template_caret(
            self.host_editor_state_mut(),
            forward,
            extend,
            now_ms,
        ) {
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn apply_property_caret_shared(&mut self, forward: bool) -> bool {
        let now_ms = self.host_now_ms();
        if op_editor_core::host_keyboard_transitions::property_caret_move(
            self.host_editor_state_mut(),
            forward,
            now_ms,
        ) {
            self.host_mark_dirty();
            return true;
        }
        if let Some(moved) = op_editor_core::host_preset_name_draft::preset_name_caret_move(
            self.host_editor_state_mut(),
            forward,
            now_ms,
        ) {
            if moved {
                self.host_mark_dirty();
            }
            return true;
        }
        false
    }
}

impl<T: EditorHostSurface + ?Sized> EditorHostSurfaceExt for T {}

/// Host-specific hooks required to drive the shared deck slideshow flow.
pub trait SlideshowHostSurface: EditorHostSurface {
    fn slideshow_has_preview(&self) -> bool;
    fn slideshow_board_scene_rect(&self) -> Option<Rect>;
    fn slideshow_canvas_rect(&self, viewport_w: f32, viewport_h: f32) -> Rect;
    fn slideshow_drag_threshold_px(&self) -> f32;
    fn slideshow_cursor(&self) -> Option<(f32, f32)>;
    fn slideshow_cursor_mut(&mut self) -> &mut Option<(f32, f32)>;
    fn slideshow_press_screen(&self) -> Option<(f32, f32)>;
    fn slideshow_press_screen_mut(&mut self) -> &mut Option<(f32, f32)>;
    fn slideshow_split_state_cursor_mut(&mut self) -> (&mut EditorState, &mut Option<(f32, f32)>);
    fn slideshow_prepare_begin(&mut self);
    fn slideshow_show_current(&mut self);
    fn slideshow_exit_preview(&mut self);
    fn slideshow_paint_preview_scene(&self, backend: &mut dyn RenderBackend, canvas_rect: Rect);
}

/// Blanket deck slideshow controller shared by `WidgetHostNative` and web `WidgetHost`.
pub trait SlideshowHostExt: SlideshowHostSurface {
    fn host_preview_slideshow_active(&self) -> bool {
        self.slideshow_has_preview() && self.host_editor_state().preview_slideshow().is_some()
    }

    fn begin_slideshow(&mut self, canvas_size: (f32, f32)) -> bool {
        if !slideshow_flow::begin_slideshow_state(self.host_editor_state_mut()) {
            return false;
        }
        self.slideshow_prepare_begin();
        self.frame_slideshow_board(canvas_size);
        self.slideshow_show_current();
        true
    }

    fn frame_slideshow_board(&mut self, canvas_size: (f32, f32)) -> bool {
        let Some(board) = self.slideshow_board_scene_rect() else {
            return false;
        };
        let moved =
            slideshow_flow::frame_slideshow_board(self.host_editor_state_mut(), board, canvas_size);
        if moved {
            self.host_mark_dirty();
        }
        moved
    }

    fn host_preview_slideshow_step(&mut self, delta: i32) -> bool {
        let active = self.slideshow_has_preview();
        if !slideshow_flow::step_slideshow(self.host_editor_state_mut(), active, delta) {
            return false;
        }
        self.slideshow_show_current();
        self.host_mark_dirty();
        true
    }

    fn host_paint_slideshow(&self, frame_backend: &mut dyn RenderBackend, canvas_rect: Rect) {
        if !self.slideshow_has_preview() {
            return;
        }
        let board = self.slideshow_board_scene_rect();
        slideshow_flow::paint_slideshow(
            frame_backend,
            self.host_editor_state(),
            self.host_theme(),
            canvas_rect,
            board,
            |backend| self.slideshow_paint_preview_scene(backend, canvas_rect),
        );
    }

    fn slideshow_toolbar_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let canvas = self.slideshow_canvas_rect(viewport_w, viewport_h);
        let (state, cursor) = self.slideshow_split_state_cursor_mut();
        if !slideshow_flow::toolbar_press(state, canvas, Point2D::new(x, y), cursor) {
            return false;
        }
        self.host_mark_dirty();
        true
    }

    fn host_slideshow_toolbar_hover(&mut self, x: f32, y: f32, viewport_w: f32, viewport_h: f32) {
        let canvas = self.slideshow_canvas_rect(viewport_w, viewport_h);
        let (state, cursor) = self.slideshow_split_state_cursor_mut();
        if slideshow_flow::toolbar_hover(state, canvas, Point2D::new(x, y), cursor) {
            self.host_mark_dirty();
        }
    }

    fn slideshow_toolbar_release(&mut self) -> bool {
        let Some(outcome) = slideshow_flow::toolbar_release(self.host_editor_state_mut()) else {
            return false;
        };
        match outcome {
            SlideshowToolbarRelease::Cancelled => {}
            SlideshowToolbarRelease::Step(delta) => {
                self.host_preview_slideshow_step(delta);
            }
            SlideshowToolbarRelease::Exit => self.slideshow_exit_preview(),
        }
        self.host_mark_dirty();
        true
    }

    fn host_preview_slideshow_to_end(&mut self, last: bool) -> bool {
        let active = self.slideshow_has_preview();
        if !slideshow_flow::slideshow_to_end(self.host_editor_state_mut(), active, last) {
            return false;
        }
        self.slideshow_show_current();
        self.host_mark_dirty();
        true
    }

    fn slideshow_board_press(&mut self, x: f32, y: f32) {
        *self.slideshow_press_screen_mut() = Some((x, y));
        *self.slideshow_cursor_mut() = Some((x, y));
    }

    fn host_preview_slideshow_release_point(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let canvas = self.slideshow_canvas_rect(viewport_w, viewport_h);
        let press_screen = self.slideshow_press_screen();
        let (state, cursor) = self.slideshow_split_state_cursor_mut();
        let (handled, dirty) =
            slideshow_flow::release_point(state, canvas, Point2D::new(x, y), press_screen, cursor);
        if dirty {
            self.host_mark_dirty();
        }
        handled
    }

    fn slideshow_board_release(&mut self) -> bool {
        let cursor = self.slideshow_cursor();
        let threshold = self.slideshow_drag_threshold_px();
        match slideshow_flow::board_release(self.slideshow_press_screen_mut(), cursor, threshold) {
            SlideshowBoardRelease::Idle => false,
            SlideshowBoardRelease::Inert => {
                self.host_mark_dirty();
                true
            }
            SlideshowBoardRelease::Step(delta) => {
                self.host_preview_slideshow_step(delta);
                self.host_mark_dirty();
                true
            }
        }
    }
}

impl<T: SlideshowHostSurface + ?Sized> SlideshowHostExt for T {}

/// Host-specific hooks for Figma-style image-fill crop dragging.
pub trait ImageCropHostSurface: EditorHostSurface {
    fn crop_drag_has_active(&self) -> bool;
    fn crop_drag_take(&mut self) -> Option<ImageCropDragState>;
    fn crop_drag_set(&mut self, drag: Option<ImageCropDragState>);
    fn crop_clear_node_drag(&mut self);
    fn crop_collab_allows_mutation(&mut self) -> bool {
        true
    }
}

/// Blanket image-crop gesture controller shared by native and web hosts.
pub trait ImageCropHostExt: ImageCropHostSurface {
    fn enter_selected_image_crop_edit(&mut self) -> bool {
        let Some(changed) = crop_flow::enter_selected_image_crop_edit(self.host_editor_state_mut())
        else {
            return false;
        };
        self.crop_clear_node_drag();
        if changed {
            self.host_mark_dirty();
        }
        true
    }

    fn exit_image_crop_edit(&mut self) -> bool {
        let had_drag = self.finish_image_crop_drag();
        let had_edit = crop_flow::clear_image_crop_editing(self.host_editor_state_mut());
        if had_edit {
            self.host_mark_dirty();
        }
        had_drag || had_edit
    }

    fn start_active_image_crop_drag(
        &mut self,
        target: &NodeId,
        hit_path: &[NodeId],
        x: f32,
        y: f32,
    ) -> bool {
        if !crop_flow::can_start_image_crop_drag(self.host_editor_state(), target) {
            return false;
        }
        if !self.crop_collab_allows_mutation() {
            return true;
        }
        self.host_refresh_layout_scene();
        let Some(drag) = crop_flow::start_image_crop_drag(
            self.host_editor_state(),
            self.host_layout_scene(),
            target,
            hit_path,
            x,
            y,
        ) else {
            return false;
        };
        self.crop_drag_set(Some(drag));
        self.crop_clear_node_drag();
        true
    }

    fn apply_image_crop_drag_cursor_move(&mut self, x: f32, y: f32) -> Option<bool> {
        if self.crop_drag_has_active() && !self.crop_collab_allows_mutation() {
            self.crop_drag_set(None);
            return Some(true);
        }
        let mut drag = self.crop_drag_take()?;
        match crop_flow::image_crop_drag_cursor_move(self.host_editor_state_mut(), &mut drag, x, y)
        {
            ImageCropMove::Detached => {
                self.host_mark_dirty();
                Some(true)
            }
            ImageCropMove::Idle => {
                self.crop_drag_set(Some(drag));
                Some(false)
            }
            ImageCropMove::Moved { changed } => {
                self.crop_drag_set(Some(drag));
                if changed {
                    self.host_invalidate_scene_cache();
                    self.host_mark_dirty();
                }
                Some(changed)
            }
        }
    }

    fn finish_image_crop_drag(&mut self) -> bool {
        let Some(drag) = self.crop_drag_take() else {
            return false;
        };
        if crop_flow::finish_image_crop_drag(self.host_editor_state_mut(), drag) {
            self.host_invalidate_scene_cache();
            self.host_mark_dirty();
        }
        true
    }
}

impl<T: ImageCropHostSurface + ?Sized> ImageCropHostExt for T {}

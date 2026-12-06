//! Editor-UI composition paint pass on `WidgetHostNative`.
//! Pulled out of `widget_host.rs` to keep the spine file under
//! the 800-line ceiling.

use super::helpers::{GIT_PANEL_CARET_H, GIT_PANEL_CARET_HALF};
use super::WidgetHostNative;
use op_editor_ui::widgets::editor_state_ext::theme_for;
use op_editor_ui::widgets::host_canvas_geometry as canvas_geometry;
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::widgets::host_surface_bridge::SlideshowHostExt;
use op_editor_ui::widgets::{
    motion_timeline, variables_panel::VariablesPanel, AIChatPlaceholder, AlignToolbar,
    CanvasViewport, GitPanel, HomeSurface, LayoutCx, PaintCx, PropertyPanel, ShapePicker,
    StatusBar, Toolbar, TopBar, Widget, TOOLBAR_WIDTH, TOP_BAR_HEIGHT,
};
use op_editor_ui::{Point2D, Rect, RenderBackend};

impl WidgetHostNative {
    /// Paint the editor-UI composition onto any [`RenderBackend`]
    /// (`jian_widgets::Painter`), backed by `jian_render::PainterSceneAdapter`.
    pub fn paint(
        &mut self,
        frame: &mut dyn RenderBackend,
        viewport_width: f32,
        viewport_height: f32,
    ) {
        self.image_input_geometry = None;
        let _shader_frame = op_editor_ui::shader_clock::begin_frame(self.now_ms);
        self.publish_viewport_geometry(viewport_width, viewport_height);
        self.rotate_chat_owner_if_session_changed();
        self.sync_theme_from_editor();
        if self.try_paint_kit_primary(frame, viewport_width, viewport_height) {
            return;
        }
        // 1. Background fill so previous-frame pixels never bleed.
        frame.fill_rect(
            Rect {
                origin: Point2D::new(0.0, 0.0),
                size: Point2D::new(viewport_width, viewport_height),
            },
            self.theme.background,
        );

        if self.editor_state.editor_ui.home.visible {
            self.ensure_system_fonts_loaded();
        }
        if self.editor_state.editor_ui.home.visible
            && self.editor_state.editor_ui.home.shown_at_ms == 0
        {
            self.editor_state.editor_ui.home.shown_at_ms = self.now_ms;
        }
        if let Some(home) = HomeSurface::for_editor_at(&self.editor_state, self.now_ms) {
            {
                let mut cx = PaintCx { backend: frame };
                home.paint(
                    &mut cx,
                    Rect::xywh(0.0, 0.0, viewport_width, viewport_height),
                );
            }
            self.home_input_geometry =
                Some(home.measure_input_geometry(frame, viewport_width, viewport_height));
            self.paint_home_overlays(frame, viewport_width, viewport_height);
            return;
        }

        let dpi = frame.dpi_scale();

        if self.editor_state.editor_ui.figma_import_in_progress {
            use op_editor_ui::widgets::figma_import_progress::ImportProgressOverlay;
            frame.fill_rect(
                Rect {
                    origin: Point2D::new(0.0, 0.0),
                    size: Point2D::new(viewport_width, viewport_height),
                },
                op_editor_ui::Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.55,
                },
            );
            let overlay = ImportProgressOverlay::for_editor(&self.editor_state, self.now_ms);
            let rect = overlay.rect(viewport_width, viewport_height);
            let mut cx = PaintCx { backend: frame };
            overlay.paint(&mut cx, rect);
            return;
        }

        // Track M-1: finalize a finished canvas ↔ device-frame merge
        // animation BEFORE anything below reads `self.preview` /
        // `device_mode_active()` this frame — an Exit whose 220ms
        // window just elapsed drops the runtime here, so the rest of
        // this pass sees the settled (real) mode immediately rather
        // than one stale frame late.
        self.settle_mode_transition();

        // APP MODE per-frame reconcile: drain rejected navs into
        // `preview.warnings` and, on a screen switch, re-center the
        // viewport on the newly-mounted screen. Runs before the `ui`
        // borrow below (and before the preview paint branch further
        // down) so the switched screen paints this same frame, not one
        // frame late, and so the `preview.warnings` write here doesn't
        // conflict with `ui`'s borrow of `self.editor_state.editor_ui`.
        let mut preview_switched = false;
        let mut switched_screen_rect = None;
        self.deliver_preview_effects();
        if let Some(preview) = self.preview.as_mut() {
            let outcome = preview.reconcile(self.now_ms);
            if outcome.repaint {
                self.editor_state.editor_ui.preview.warnings = preview.warnings().to_vec();
            }
            if outcome.switched {
                preview_switched = true;
                switched_screen_rect = preview.current_screen_scene_rect();
            }
        }
        if preview_switched {
            if self.device_mode_active() {
                self.on_preview_screen_switched(viewport_width, viewport_height);
            } else if let Some(rect) = switched_screen_rect {
                self.center_canvas_on(rect, viewport_width, viewport_height);
            }
        }

        // Advance a playing motion timeline to this frame's time.
        self.editor_state.tick_motion_timeline(self.now_ms);
        // Rebuild the layout-resolved render scene ONCE for the whole
        // paint pass. Every widget builder below reads `editor_state`
        // directly; the canvas reads `self.layout_scene`.
        self.refresh_layout_scene();
        // Presenting a deck hides the EDITING chrome — rails, tool column,
        // chat, status bar. It is paint-side policy only: no panel state is
        // touched, so leaving the presentation restores exactly the layout
        // the user had without anything having to remember it. The TopBar
        // stays: it carries the preview toggle, so there is always a visible
        // way out besides Esc and the toolbar's own exit.
        let presenting = self.preview_slideshow_active();
        // The generation workspace chrome replaces the TopBar / rails
        // while docked: header + toolbar + dock background paint UNDER
        // the canvas here, and the deck strip's board rasters paint
        // over the canvas bottom after the pinned chat (§8.1 below).
        // The canvas itself and the chat panel paint through the
        // ordinary sections below at the docked `canvas_region`.
        let workspace_visible = self.workspace_visible() && !presenting;
        if workspace_visible {
            self.paint_workspace_chrome(frame, viewport_width, viewport_height);
        }
        if self.device_mode_active() && self.preview_device_frame.is_none() {
            // Paint owns authoritative viewport dimensions; enter-time
            // cached dimensions can still be zero on a fresh host.
            self.recompute_device_frame(viewport_width, viewport_height);
        }
        if self.preview_slideshow_active() {
            // Same reason: the presented board is framed against the stage
            // paint actually has, so a slide advanced by a key press or a
            // window resized mid-presentation both land framed.
            let stage = self.preview_canvas_rect(viewport_width, viewport_height);
            self.frame_slideshow_board((stage.size.x, stage.size.y));
        }
        // 2. TopBar — painted only on the desktop; mobile layout replaces
        //    it with the floating action cluster below.
        let top_bar = TopBar::for_editor_ui(&self.editor_state.editor_ui);
        let top_bar_rect = Rect {
            origin: Point2D::new(0.0, 0.0),
            size: Point2D::new(viewport_width, TOP_BAR_HEIGHT),
        };
        if !self.editor_state.editor_ui.touch_chrome() && !workspace_visible {
            {
                let mut cx = PaintCx { backend: frame };
                top_bar.paint(&mut cx, top_bar_rect);
            }
        }

        // 3. The left rail — painted BEFORE the canvas on the desktop
        //    (it pushes the canvas) and AFTER it in mobile layout (it
        //    overlays the canvas).
        // The works reader is a takeover: a tablet's persistent layer
        // rail belongs to the professional view only.
        let persistent_layers = !workspace_visible
            && !self.works_reader_visible()
            && (!self.editor_state.editor_ui.touch_chrome()
                || (self.editor_state.editor_ui.expanded_touch_layout()
                    && self.editor_state.editor_ui.sidebar_open));
        if persistent_layers {
            self.paint_left_rail(frame, viewport_width, viewport_height);
        }

        // 4. CanvasViewport — middle band, respects sidebar
        //    collapse state. It paints before the right rail so
        //    PropertyPanel popovers can extend into the canvas.
        let canvas_rect =
            canvas_geometry::canvas_rect(&self.editor_state, viewport_width, viewport_height);
        let canvas_w = canvas_rect.size.x;
        let canvas_h = canvas_rect.size.y;
        if canvas_w > 0.0 && canvas_h > 0.0 {
            if self.preview.is_some() {
                if presenting {
                    let stage = self.preview_canvas_rect(viewport_width, viewport_height);
                    frame.fill_rect(stage, self.theme.canvas_surface);
                    self.paint_slideshow(frame, stage);
                } else {
                    frame.fill_rect(canvas_rect, self.theme.canvas_surface);
                    if self.device_mode_active() {
                        self.paint_device_frame(frame, canvas_rect);
                    } else if let Some(preview) = self.preview.as_ref() {
                        preview.paint_scene(
                            frame,
                            canvas_rect,
                            (
                                self.editor_state.viewport.pan_x,
                                self.editor_state.viewport.pan_y,
                            ),
                            self.editor_state.viewport.zoom,
                            self.now_ms,
                        );
                    }
                    self.paint_preview_switcher(frame, canvas_rect);
                    self.paint_screen_switcher(frame, canvas_rect);
                }
            } else {
                let transition_scene =
                    op_editor_ui::widgets::canvas_paint_scene::canvas_paint_scene(
                        &self.editor_state,
                        &self.layout_scene,
                        self.layout_transition.as_ref(),
                        self.now_ms,
                    );
                let canvas_scene = transition_scene.as_ref().unwrap_or(&self.layout_scene);
                let mut canvas = CanvasViewport::from_editor(&self.editor_state, canvas_scene);
                canvas.now_ms = self.now_ms;
                // Gestures paint at full quality (shadows and blurs stay on),
                // so no frame ever swaps from degraded to sharp when a pan,
                // zoom or drag ends; `canvas.fast_interaction` stays off.
                canvas.set_node_drag_active(self.node_drag.as_ref().is_some_and(|drag| drag.moved));
                canvas.set_node_drag_overlay(self.node_drag_overlay_for_paint());
                let mut cx = PaintCx { backend: frame };
                canvas.paint(&mut cx, canvas_rect);
            }
        }

        if !presenting && !workspace_visible {
            self.paint_comment_pins_layer(frame, viewport_width, viewport_height);
        }
        self.paint_works_reader(frame, viewport_width, viewport_height);
        if !presenting {
            self.paint_mobile_sheet_scrim(frame, viewport_width, viewport_height);
        }

        // Touch overlay: Layers paints after the canvas. Expanded's
        // persistent rail already painted before it and pushed the canvas.
        if self.editor_state.editor_ui.touch_chrome()
            && !presenting
            && self.editor_state.editor_ui.mobile_sheet
                == Some(op_editor_core::size_class::MobileSheetKind::Layers)
        {
            self.paint_mobile_layers_sheet(frame, viewport_width, viewport_height);
        }

        // 5. PropertyPanel — only when selection.
        let property_panel = PropertyPanel::for_selection_at_with_scene(
            &self.editor_state,
            &self.layout_scene,
            self.now_ms,
        );
        let touch_layout = self.editor_state.editor_ui.touch_chrome();
        let properties_open = !touch_layout
            || self.editor_state.editor_ui.expanded_touch_layout()
            || self.editor_state.editor_ui.mobile_sheet
                == Some(op_editor_core::size_class::MobileSheetKind::Properties);
        if let Some(panel) = property_panel
            .as_ref()
            .filter(|_| !presenting && properties_open && !workspace_visible)
        {
            let property_rect = self.property_rect(viewport_width, viewport_height);
            let mut cx = PaintCx { backend: frame };
            if self.editor_state.editor_ui.compact_layout()
                || self.editor_state.editor_ui.medium_layout()
            {
                crate::widget_host::paint_mobile::paint_property_sheet(
                    &self.editor_state,
                    panel,
                    &mut cx,
                    property_rect,
                );
            } else {
                panel.paint(&mut cx, property_rect);
            }
        }

        // 5b. VariablesPanel — mirrors TS' `{}` toolbar toggle as a
        //     floating canvas overlay next to the toolbar.
        if let Some(vars_rect) = self
            .variables_panel_rect(viewport_width, viewport_height)
            .filter(|_| !presenting && !workspace_visible)
        {
            let vars = VariablesPanel::for_editor_at(&self.editor_state, self.now_ms);
            let mut cx = PaintCx { backend: frame };
            vars.paint(&mut cx, vars_rect);
        }

        // 5b-1. Theme-preset dropdown (#20) — painted after the panel
        //       so the functional menu covers the panel's static stub
        //       rows (variables_preset_press.rs owns the geometry).
        if let Some((preset_menu, preset_menu_rect)) = self
            .variables_preset_menu_with_rect(viewport_width, viewport_height)
            .filter(|_| !presenting && !workspace_visible)
        {
            let mut cx = PaintCx { backend: frame };
            preset_menu.paint(&mut cx, preset_menu_rect);
        }

        // 6. Toolbar — floating column.
        let toolbar = Toolbar::for_editor(&self.editor_state);
        let toolbar_h = toolbar
            .layout(&LayoutCx {
                available_width: TOOLBAR_WIDTH,
                dpi,
            })
            .rect
            .size
            .y;
        let toolbar_rect = canvas_geometry::toolbar_rect(&self.editor_state, toolbar_h);
        let touch_layout = self.editor_state.editor_ui.touch_chrome();
        if canvas_geometry::toolbar_fits(canvas_w)
            && !presenting
            && !touch_layout
            && !workspace_visible
        {
            let mut cx = PaintCx { backend: frame };
            toolbar.paint(&mut cx, toolbar_rect);
        }

        // 7. AIChatPlaceholder — painted LAST so it sits on top
        //    of the toolbar in any overlap region (matches the
        //    user's requested z-order: chat above toolbar).
        let chat_open = !touch_layout
            || self.editor_state.editor_ui.mobile_sheet
                == Some(op_editor_core::size_class::MobileSheetKind::Ai);
        if let Some(chat_rect) = self
            .ai_chat_rect(viewport_width, viewport_height)
            .filter(|_| {
                !presenting && chat_open && !self.editor_state.editor_ui.workspace_drawer_active()
            })
        {
            let chat = AIChatPlaceholder::from_editor_at(&self.editor_state, self.now_ms)
                .owned_by(self.chat_panel_owner);
            let mut cx = PaintCx { backend: frame };
            chat.paint(&mut cx, chat_rect);
        }
        if !presenting {
            self.paint_rail_canvas_edge(frame, viewport_height);
        }

        // 7.9. Motion timeline, docked under the canvas region.
        motion_timeline::paint(frame, &self.editor_state, viewport_width, viewport_height);

        // 8. StatusBar — floating bottom-right.
        if let Some(status_rect) =
            canvas_geometry::status_bar_rect(&self.editor_state, viewport_width, viewport_height)
                .filter(|_| !presenting && !touch_layout)
        {
            let status = StatusBar::for_editor(&self.editor_state);
            let mut cx = PaintCx { backend: frame };
            status.paint(&mut cx, status_rect);
        }

        if workspace_visible {
            self.paint_workspace_strip(frame, viewport_width, viewport_height);
            self.paint_workspace_banners(frame, viewport_width, viewport_height);
            self.paint_workspace_drawer(frame, viewport_width, viewport_height);
            self.paint_workspace_quality_overlay(frame, viewport_width, viewport_height);
            self.paint_workspace_focus_ring(frame, viewport_width, viewport_height);
        }

        // 8.4. Floating align/distribute toolbar — visible whenever
        //      2+ nodes are selected. Sits above the canvas but
        //      below status / modal overlays.
        let canvas_region = canvas_rect;
        if self.preview.is_none()
            && !touch_layout
            && !workspace_visible
            && self.editor_state.editor_ui.mobile_sheet.is_none()
        {
            if let Some(toolbar) =
                AlignToolbar::for_canvas_region(canvas_region, &self.editor_state)
            {
                let hover = self.editor_state.editor_ui.align_toolbar_hover;
                toolbar.paint(frame, &self.theme, hover);
            }
        }

        // 8.5. Marquee selection rect — painted above canvas but
        //      below the floating pickers / status. Visible only
        //      while the user is dragging a rect-select on empty
        //      canvas (Select tool). Never in preview mode.
        if let Some(rect) = self
            .marquee_drag
            .filter(|_| self.preview.is_none() && !workspace_visible)
            .as_ref()
            .and_then(canvas_geometry::marquee_rect)
        {
            {
                let primary = self.theme.primary;
                let fill = op_editor_ui::Color {
                    r: primary.r,
                    g: primary.g,
                    b: primary.b,
                    a: primary.a * 0.12,
                };
                frame.fill_rect(rect, fill);
                frame.stroke_rect(rect, primary, 1.0);
            }
        }

        // 8.6. PropertyPanel overlays — painted after canvas floating
        //      controls so the image-fill popover can cover the zoom
        //      status pill when it extends into the canvas.
        let properties_open = !touch_layout
            || self.editor_state.editor_ui.expanded_touch_layout()
            || self.editor_state.editor_ui.mobile_sheet
                == Some(op_editor_core::size_class::MobileSheetKind::Properties);
        if let Some(panel) = property_panel
            .as_ref()
            .filter(|_| !presenting && properties_open && !workspace_visible)
        {
            let property_rect = self.property_rect(viewport_width, viewport_height);
            let mut cx = PaintCx { backend: frame };
            panel.paint_overlays(&mut cx, property_rect);
            self.image_input_geometry = panel.image_popover_input_geometry(property_rect, frame);
        }

        self.paint_mobile_chrome(frame, viewport_width, viewport_height);

        self.paint_top_bar_tooltip_overlay(frame, &top_bar, top_bar_rect, viewport_width);

        if let Some(panel_rect) = self.git_panel_rect(viewport_width, viewport_height) {
            let panel = GitPanel::for_editor_at(&self.editor_state, self.now_ms)
                .expect("git_panel_rect is Some, so the panel is open");
            let git_theme = theme_for(&self.editor_state.editor_ui);
            let mut cx = PaintCx { backend: frame };
            panel.paint(&mut cx, panel_rect);

            if let Some(btn_cx) = self.topbar_git_button_center_x(&top_bar, top_bar_rect) {
                let half = GIT_PANEL_CARET_HALF;
                let top = panel_rect.origin.y;
                let caret_x = btn_cx.clamp(
                    panel_rect.origin.x + half + 2.0,
                    panel_rect.origin.x + panel_rect.size.x - half - 2.0,
                );
                let tip = Point2D::new(caret_x, top - GIT_PANEL_CARET_H);
                let base_l = Point2D::new(caret_x - half, top + 0.5);
                let base_r = Point2D::new(caret_x + half, top + 0.5);
                cx.backend
                    .fill_polygon(&[tip, base_l, base_r], git_theme.popover);
                cx.backend.stroke_line(tip, base_l, git_theme.border, 1.0);
                cx.backend.stroke_line(tip, base_r, git_theme.border, 1.0);
            }
        }

        let ui = &self.editor_state.editor_ui;

        if ui.shape_picker.open {
            let picker_rect = self.shape_picker_rect(viewport_width, viewport_height);
            let picker = ShapePicker::for_editor_ui(&self.editor_state.editor_ui);
            let mut cx = PaintCx { backend: frame };
            picker.paint(&mut cx, picker_rect);
        }

        if ui.import_menu_open {
            use op_editor_ui::widgets::ImportMenu;
            let (anchor, menu_viewport) = self.import_menu_anchor(viewport_width, viewport_height);
            let menu = ImportMenu::for_editor_ui(&self.editor_state.editor_ui);
            let mut cx = PaintCx { backend: frame };
            menu.paint_select(&mut cx, anchor, menu_viewport);
        }

        op_editor_ui::widgets::locale_picker::paint_locale_picker_overlay(
            &self.editor_state,
            frame,
            viewport_width,
        );

        let touch_presenting = presenting && ui.touch_chrome();
        if let Some(panel) = (!touch_presenting)
            .then(|| {
                op_editor_ui::widgets::CollabPanel::for_editor_ui_at(
                    &self.editor_state.editor_ui,
                    self.now_ms,
                )
            })
            .flatten()
        {
            let panel_rect =
                op_editor_ui::widgets::touch_overlay_geometry::collaboration_panel_rect(
                    &self.editor_state,
                    &panel,
                    viewport_width,
                    viewport_height,
                );
            let mut cx = PaintCx { backend: frame };
            panel.paint(&mut cx, panel_rect);
        }

        if ui.file_menu_open {
            self.paint_file_menu_overlay(frame, viewport_width);
        }
        if ui.export_quick_menu_open {
            self.paint_export_quick_menu_overlay(frame, viewport_width);
        }

        if ui.figma_import_open {
            use op_editor_ui::widgets::figma_import::FigmaImportModal;
            frame.fill_rect(
                Rect {
                    origin: Point2D::new(0.0, 0.0),
                    size: Point2D::new(viewport_width, viewport_height),
                },
                op_editor_ui::Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.45,
                },
            );
            let modal = FigmaImportModal::for_editor(&self.editor_state);
            let modal_rect = modal.rect(viewport_width, viewport_height);
            let mut cx = PaintCx { backend: frame };
            modal.paint(&mut cx, modal_rect);
        }

        if ui.export_dialog_open {
            use op_editor_ui::widgets::ExportDialog;
            frame.fill_rect(
                Rect {
                    origin: Point2D::new(0.0, 0.0),
                    size: Point2D::new(viewport_width, viewport_height),
                },
                op_editor_ui::Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.45,
                },
            );
            let dlg = ExportDialog::for_editor(&self.editor_state, viewport_width, viewport_height);
            dlg.paint(frame, &self.theme, &self.editor_state.editor_ui);
        }

        if !touch_presenting {
            self.paint_login_modal_overlay(frame, viewport_width, viewport_height);
        }

        if !touch_presenting && ui.account_ui_available && ui.account_menu_open {
            use op_editor_ui::widgets::account_menu::AccountMenu;
            if let Some(menu) = AccountMenu::for_editor_ui(&self.editor_state.editor_ui) {
                let menu_rect = op_editor_ui::widgets::touch_overlay_geometry::account_menu_rect(
                    &self.editor_state,
                    &menu,
                    viewport_width,
                );
                let mut cx = PaintCx { backend: frame };
                menu.paint(&mut cx, menu_rect);
            }
        }

        if !touch_presenting {
            self.paint_agent_settings_modal_overlay(frame, viewport_width, viewport_height);
        }

        if let Some(state) = self.editor_state.ui.color_picker.clone() {
            use op_editor_ui::widgets::color_picker::ColorPicker;
            let picker = ColorPicker::for_state_at(&self.editor_state, state, self.now_ms);
            let picker_rect = picker.rect(viewport_width, viewport_height);
            let mut cx = PaintCx { backend: frame };
            picker.paint(&mut cx, picker_rect);
        }

        if let Some(state) = self.editor_state.editor_ui.layer_context_menu.clone() {
            use op_editor_ui::widgets::layer_context_menu::LayerContextMenu;
            let menu = LayerContextMenu::for_state(&self.editor_state, state);
            let menu_rect = menu.rect();
            let mut cx = PaintCx { backend: frame };
            menu.paint(&mut cx, menu_rect);
        }

        if let Some(state) = self.editor_state.ui.path_anchor_menu.clone() {
            use op_editor_ui::widgets::path_anchor_context_menu::PathAnchorContextMenu;
            let menu = PathAnchorContextMenu::for_state(&self.editor_state, state);
            let mut cx = PaintCx { backend: frame };
            menu.paint(&mut cx);
        }

        self.paint_floating_panels(frame, viewport_width, viewport_height);

        if self.editor_state.editor_ui.file_drop_active {
            let drop_rect =
                canvas_geometry::canvas_rect(&self.editor_state, viewport_width, viewport_height);
            let target = self
                .editor_state
                .editor_ui
                .file_drop_target
                .clone()
                .and_then(|id| self.node_screen_rect(&id, viewport_width, viewport_height));
            op_editor_ui::widgets::file_drop_overlay::paint_file_drop_overlay(
                frame,
                &self.theme,
                self.editor_state.editor_ui.effective_locale(),
                drop_rect,
                target,
            );
        }

        self.paint_save_name_dialog(frame, viewport_width, viewport_height);
        self.paint_topmost_overlays(frame, viewport_width, viewport_height);
    }
}

//! Shared floating-picker press dispatch, chrome input blur, preview/screen
//! switcher chrome, and modal/dropdown cursor hovers for both `op-host-native`
//! and `op-host-web`.

use op_editor_core::{
    ButtonPressTarget, CollabDocumentMutation, CollabEditSource, CollabUnsupportedFeature,
    DesignMdRequest, PreviewDeviceKind,
};

use super::color_picker::{drag_for_hit, ColorPicker, ColorPickerHit};
use super::component_browser_flow::{self, ComponentBrowserOutcome};
use super::cursor_hover_flow as hover_flow;
use super::host_canvas_geometry::{self as canvas_geometry, pinned_chat, PinnedChat};
use super::host_surface_bridge::{EditorHostSurface, EditorHostSurfaceExt};
use super::icon_picker_flow::{self, IconPickerPressOutcome};
use super::overlay_hover_flow;
use super::variables_panel_geometry_flow as vars_geometry;
use super::{
    press_flow, AIChatPlaceholder, DesignMdHit, DesignMdPanel, ExportDialog, PaintCx,
    PreviewDeviceSwitcher, ScreenSwitcherPills,
};
use crate::{Point2D, Rect, RenderBackend};

/// Host hooks for shared floating-picker press dispatch, chrome input blur,
/// preview/screen switcher chrome, and modal/dropdown cursor hovers.
pub trait OverlayPickerHostSurface: EditorHostSurface {
    fn picker_variables_search_active(&self) -> bool;
    fn picker_commit_property_focus(&mut self);
    fn picker_commit_settings_focus(&mut self);
    fn picker_blur_text_inputs(&mut self);

    fn picker_collab_allows_mutation(&mut self, mutation: CollabDocumentMutation) -> bool;
    fn picker_collab_allows_mutation_from(
        &mut self,
        mutation: CollabDocumentMutation,
        source: CollabEditSource,
    ) -> bool;
    fn picker_collab_allows_color_picker(&mut self) -> bool;

    fn picker_start_design_md_drag(&mut self, grab_dx: f32, grab_dy: f32);
    fn picker_start_component_browser_drag(&mut self, grab_dx: f32, grab_dy: f32);
    fn picker_start_icon_picker_drag(&mut self, grab_dx: f32, grab_dy: f32);
    fn picker_supports_color_text_focus(&self) -> bool;
    fn picker_supports_instance_write_scope(&self) -> bool;

    fn picker_import_menu_anchor(&self, vw: f32, vh: f32) -> (Rect, Rect);
    fn picker_login_modal_allowed(&self) -> bool;
}

pub trait OverlayPickerHostExt: OverlayPickerHostSurface {
    fn any_text_input_focused_shared(&self) -> bool {
        let state = self.host_editor_state();
        let eui = &state.editor_ui;
        let git = &eui.git_panel;
        state.ui.property_focus.is_some()
            || eui.variable_row_focus.is_some()
            || eui.effect_param_focus.is_some()
            || eui.variables_theme_rename_axis.is_some()
            || eui.variables_variant_rename_value.is_some()
            || eui.collab.panel.join_address_focused
            || eui.preset_name_input_active()
            || self.picker_variables_search_active()
            || eui.agent_settings.focus.is_some()
            || eui.chat_model_picker.open
            || state.chat.focused
            || git.commit_focused
            || git.remote_focused
            || git.https_focused
            || git.branch_create_focused
            || git.author_name_focused
            || git.author_email_focused
            || git
                .clone_form
                .as_ref()
                .is_some_and(|form| form.focus.is_some())
    }

    fn blur_text_inputs_shared(&mut self) -> bool {
        let was_focused = self.any_text_input_focused_shared();
        self.picker_commit_property_focus();
        self.picker_commit_settings_focus();
        let now_ms = self.host_now_ms();
        let state = self.host_editor_state_mut();
        state.editor_ui.blur_collab_join_input();
        let _ = state.editor_ui.git_panel.defocus_text_inputs();
        state.editor_ui.variables_preset_name_focus = false;
        state.editor_ui.variables_search_focus = false;
        state.editor_ui.close_chat_model_picker();
        state.chat.blur_input(now_ms);
        if was_focused {
            self.host_mark_dirty();
        }
        was_focused
    }

    fn dispatch_design_md_press_shared(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        let Some(panel_rect) = self.design_md_panel_rect(vw, vh) else {
            return false;
        };
        let point = Point2D::new(x, y);
        let Some((hit, pressed_button)) = DesignMdPanel::for_editor(self.host_editor_state())
            .and_then(|p| {
                Some((
                    p.hit_test(panel_rect, point)?,
                    p.hover_at(panel_rect, point),
                ))
            })
        else {
            return false;
        };
        if let Some(button) = pressed_button {
            self.host_editor_state_mut().editor_ui.pressed_button =
                Some(ButtonPressTarget::DesignMd(button));
        }
        match hit {
            DesignMdHit::Close => {
                let panel = &mut self.host_editor_state_mut().editor_ui.design_md_panel;
                panel.open = false;
                panel.hover = None;
            }
            DesignMdHit::DragHeader => {
                self.picker_start_design_md_drag(x - panel_rect.origin.x, y - panel_rect.origin.y);
            }
            DesignMdHit::ToggleSection(index) => {
                self.host_editor_state_mut()
                    .editor_ui
                    .design_md_panel
                    .expanded ^= 1u8 << index;
            }
            DesignMdHit::Import => {
                if self.picker_collab_allows_mutation_from(
                    CollabDocumentMutation::Unsupported(CollabUnsupportedFeature::RootMetadata),
                    CollabEditSource::Import,
                ) {
                    self.host_editor_state_mut()
                        .editor_ui
                        .design_md_panel
                        .request = Some(DesignMdRequest::Import);
                }
            }
            DesignMdHit::AutoGenerate => {
                if self.picker_collab_allows_mutation_from(
                    CollabDocumentMutation::Unsupported(CollabUnsupportedFeature::RootMetadata),
                    CollabEditSource::Ai,
                ) {
                    self.host_editor_state_mut()
                        .editor_ui
                        .design_md_panel
                        .request = Some(DesignMdRequest::AutoGenerate);
                }
            }
            DesignMdHit::Export => {
                self.host_editor_state_mut()
                    .editor_ui
                    .design_md_panel
                    .request = Some(DesignMdRequest::Export);
            }
            DesignMdHit::Remove => {
                if !self.picker_collab_allows_mutation(CollabDocumentMutation::Unsupported(
                    CollabUnsupportedFeature::RootMetadata,
                )) {
                    self.host_mark_dirty();
                    return true;
                }
                let state = self.host_editor_state_mut();
                let snap = state.snapshot_for_history();
                state.doc.design_md = None;
                state.editor_ui.design_md_panel.scroll.offset = 0.0;
                state.history_push_past(snap);
            }
            DesignMdHit::Inside => {
                self.picker_blur_text_inputs();
            }
        }
        self.host_mark_dirty();
        true
    }

    fn dispatch_color_picker_press_shared(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        let Some(state) = self.host_editor_state().ui.color_picker.clone() else {
            return false;
        };
        let picker = ColorPicker::for_state(self.host_editor_state(), state.clone());
        let panel = picker.rect(vw, vh);
        let point = Point2D::new(x, y);
        let hit = picker.hit_test(panel, point);
        if matches!(
            hit,
            Some(
                ColorPickerHit::HexInput
                    | ColorPickerHit::RgbInput(_)
                    | ColorPickerHit::Eyedropper
                    | ColorPickerHit::Inside
                    | ColorPickerHit::SvBox
                    | ColorPickerHit::HueSlider
            )
        ) && !self.picker_collab_allows_color_picker()
        {
            return true;
        }
        let text_focus = self.picker_supports_color_text_focus();
        let instance_scope_enabled = self.picker_supports_instance_write_scope();
        match hit {
            Some(ColorPickerHit::Close) => {
                let _ = self.host_editor_state_mut().close_color_picker();
                self.host_mark_dirty();
                true
            }
            Some(ColorPickerHit::HexInput) => {
                if text_focus {
                    let es = self.host_editor_state_mut();
                    es.color_picker_blur_rgb();
                    es.color_picker_focus_hex();
                    self.host_mark_dirty();
                }
                true
            }
            Some(ColorPickerHit::RgbInput(channel)) => {
                if text_focus {
                    let es = self.host_editor_state_mut();
                    es.color_picker_blur_hex();
                    es.color_picker_focus_rgb(channel);
                    self.host_mark_dirty();
                }
                true
            }
            Some(ColorPickerHit::Eyedropper) | Some(ColorPickerHit::Inside) => {
                if text_focus {
                    let es = self.host_editor_state_mut();
                    es.color_picker_blur_hex();
                    es.color_picker_blur_rgb();
                    self.host_mark_dirty();
                }
                true
            }
            Some(hit @ (ColorPickerHit::SvBox | ColorPickerHit::HueSlider)) => {
                if text_focus {
                    let es = self.host_editor_state_mut();
                    es.color_picker_blur_hex();
                    es.color_picker_blur_rgb();
                }
                if let Some(kind) = drag_for_hit(hit) {
                    let instance_scope = instance_scope_enabled
                        .then(|| {
                            self.host_editor_state_mut()
                                .begin_instance_write_for_anchor()
                        })
                        .flatten();
                    match hit {
                        ColorPickerHit::SvBox => {
                            let (s, v) = picker.sv_at(panel, point);
                            let _ = self
                                .host_editor_state_mut()
                                .color_picker_set_hsv(state.hue, s, v);
                        }
                        ColorPickerHit::HueSlider => {
                            let h = picker.hue_at(panel, point);
                            let _ = self
                                .host_editor_state_mut()
                                .color_picker_set_hsv(h, state.sat, state.val);
                        }
                        _ => {}
                    }
                    if let Some(scope) = instance_scope {
                        self.host_editor_state_mut().finish_instance_write(scope);
                    }
                    self.host_editor_state_mut()
                        .color_picker_set_drag(Some(kind));
                }
                self.host_mark_dirty();
                true
            }
            None => {
                let _ = self.host_editor_state_mut().close_color_picker();
                self.host_mark_dirty();
                false
            }
        }
    }

    fn dispatch_component_browser_press_shared(
        &mut self,
        x: f32,
        y: f32,
        vw: f32,
        vh: f32,
    ) -> bool {
        let Some(panel_rect) = self.component_browser_panel_rect(vw, vh) else {
            return false;
        };
        match component_browser_flow::apply_press(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
        ) {
            ComponentBrowserOutcome::Miss => return false,
            ComponentBrowserOutcome::Consumed => {}
            ComponentBrowserOutcome::StartDrag { grab_dx, grab_dy } => {
                self.picker_start_component_browser_drag(grab_dx, grab_dy);
            }
            ComponentBrowserOutcome::InsertComponent {
                kit_id,
                component_id,
            } => {
                if !self.picker_collab_allows_mutation(CollabDocumentMutation::Unsupported(
                    CollabUnsupportedFeature::UIKit,
                )) {
                    return true;
                }
                self.host_editor_state_mut()
                    .editor_ui
                    .component_browser_pending_insert = Some((kit_id, component_id));
            }
            ComponentBrowserOutcome::BlurInputs => {
                self.picker_blur_text_inputs();
            }
        }
        self.host_mark_dirty();
        true
    }

    fn dispatch_prompt_center_press_shared(
        &mut self,
        x: f32,
        y: f32,
        vw: f32,
        vh: f32,
        epoch_ms: u64,
    ) -> bool {
        let Some(panel_rect) = self.prompt_center_panel_rect(vw, vh) else {
            return false;
        };
        let now_ms = self.host_now_ms();
        let Some(changed) = press_flow::press_prompt_center(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
            now_ms,
            epoch_ms,
        ) else {
            return false;
        };
        if changed {
            self.host_mark_dirty();
        }
        true
    }

    fn dispatch_scene_template_press_shared(
        &mut self,
        x: f32,
        y: f32,
        vw: f32,
        vh: f32,
    ) -> Option<bool> {
        let panel_rect = self.scene_template_panel_rect(vw, vh)?;
        let now_ms = self.host_now_ms();
        press_flow::press_scene_template_center(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
            now_ms,
        )
    }

    fn dispatch_icon_picker_press_shared(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        let Some(panel_rect) = self.icon_picker_panel_rect(vw, vh) else {
            return false;
        };
        match icon_picker_flow::apply_press(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
        ) {
            IconPickerPressOutcome::Miss => return false,
            IconPickerPressOutcome::Consumed => {}
            IconPickerPressOutcome::StartDrag { grab_dx, grab_dy } => {
                self.picker_start_icon_picker_drag(grab_dx, grab_dy);
            }
            IconPickerPressOutcome::SelectIcon {
                collection,
                name,
                replace_selection,
                feature,
            } => {
                if !self.picker_collab_allows_mutation(CollabDocumentMutation::Unsupported(feature))
                {
                    return true;
                }
                let (_cx0, _cy0, cw, ch) =
                    canvas_geometry::canvas_region(self.host_editor_state(), vw, vh);
                if icon_picker_flow::apply_select_icon(
                    self.host_editor_state_mut(),
                    &collection,
                    &name,
                    replace_selection,
                    cw,
                    ch,
                ) {
                    self.host_mark_dirty();
                }
            }
            IconPickerPressOutcome::BlurInputs => {
                self.picker_blur_text_inputs();
            }
        }
        self.host_mark_dirty();
        true
    }

    fn cursor_move_missing_fonts_and_diagnostics_shared(
        &mut self,
        x: f32,
        y: f32,
        vw: f32,
        vh: f32,
    ) -> Option<bool> {
        if self.host_editor_state().editor_ui.missing_fonts_modal_open {
            let changed = hover_flow::missing_fonts_modal_hover(
                self.host_editor_state_mut(),
                vw,
                vh,
                Point2D::new(x, y),
            );
            if changed {
                self.host_mark_dirty();
            }
            return Some(changed);
        }
        if self
            .host_editor_state()
            .editor_ui
            .html_import_diagnostics_open
            && self.update_html_import_diagnostics_hover(x, y, vw, vh)
        {
            return Some(true);
        }
        None
    }

    fn cursor_move_export_and_account_modals_shared(
        &mut self,
        x: f32,
        y: f32,
        vw: f32,
        vh: f32,
    ) -> Option<bool> {
        let point = Point2D::new(x, y);
        if self.host_editor_state().editor_ui.export_dialog_open {
            let dlg = ExportDialog::for_editor(self.host_editor_state(), vw, vh);
            let changed = dlg.update_hover(point, &mut self.host_editor_state_mut().editor_ui);
            if changed {
                self.host_mark_dirty();
            }
            return Some(changed);
        }
        if self.picker_login_modal_allowed() && self.host_editor_state().editor_ui.login_modal_open
        {
            let changed =
                hover_flow::login_modal_hover(self.host_editor_state_mut(), vw, vh, point);
            if changed {
                self.host_mark_dirty();
            }
            return Some(changed);
        }
        if self.host_editor_state().editor_ui.account_ui_available
            && self.host_editor_state().editor_ui.account_menu_open
        {
            let changed = hover_flow::account_menu_hover(self.host_editor_state_mut(), vw, point);
            if changed {
                self.host_mark_dirty();
            }
            return Some(changed);
        }
        None
    }

    fn update_shared_dropdown_hovers(&mut self, point: Point2D, vw: f32, vh: f32) -> bool {
        if self.host_editor_state().editor_ui.export_quick_menu_open {
            self.host_refresh_layout_scene();
            let panel = self.export_quick_menu_rect(vw);
            if overlay_hover_flow::update_export_quick_menu_hover(
                self.host_editor_state_mut(),
                panel,
                point,
            ) {
                self.host_mark_dirty();
                return true;
            }
        }
        if self.host_editor_state().editor_ui.import_menu_open {
            self.host_refresh_layout_scene();
            let (anchor, viewport) = self.picker_import_menu_anchor(vw, vh);
            if overlay_hover_flow::update_import_menu_hover(
                self.host_editor_state_mut(),
                anchor,
                viewport,
                point,
            ) {
                self.host_mark_dirty();
                return true;
            }
        }
        if self.host_editor_state().editor_ui.locale_picker.open
            && super::locale_picker::update_locale_picker_hover(
                self.host_editor_state_mut(),
                vw,
                point,
            )
        {
            self.host_mark_dirty();
            return true;
        }
        if self.host_editor_state().editor_ui.shape_picker.open {
            self.host_refresh_layout_scene();
            let panel = self.shape_picker_rect(vw, vh);
            if overlay_hover_flow::update_shape_picker_hover(
                self.host_editor_state_mut(),
                panel,
                point,
            ) {
                self.host_mark_dirty();
                return true;
            }
        }
        false
    }
}

impl<T: OverlayPickerHostSurface + ?Sized> OverlayPickerHostExt for T {}

/// Pure free-function helpers for VariablesPanel resize and preview/screen
/// switcher chrome (zero trait boilerplate on either host).
pub fn apply_variables_panel_resize_free(
    state: &mut op_editor_core::EditorState,
    edge: Option<super::variables_panel::VariablesResizeEdge>,
    rect: Option<Rect>,
    x: f32,
    y: f32,
) -> Option<bool> {
    let edge = edge?;
    let rect = rect?;
    Some(vars_geometry::resize_from_cursor(state, edge, rect, x, y))
}

pub fn resolve_pinned_chat_rect_free(
    state: &op_editor_core::EditorState,
    now_ms: u64,
    vw: f32,
    vh: f32,
) -> Option<Option<Rect>> {
    match pinned_chat(state, vw, vh) {
        Some(PinnedChat::At(rect)) => Some(Some(rect)),
        Some(PinnedChat::Closed) => Some(None),
        Some(PinnedChat::Composer { x, bottom, width }) => {
            let panel = AIChatPlaceholder::from_editor_at(state, now_ms);
            let height = panel.composer_only_height(width);
            Some(Some(Rect {
                origin: Point2D::new(x, bottom - height),
                size: Point2D::new(width, height),
            }))
        }
        None => None,
    }
}

pub fn paint_preview_switcher_free(
    state: &op_editor_core::EditorState,
    theme: &crate::Theme,
    backend: &mut dyn RenderBackend,
    canvas_rect: Rect,
) {
    let locale = state.editor_ui.effective_locale();
    let preview = &state.editor_ui.preview;
    let switcher = PreviewDeviceSwitcher {
        labels: [
            op_i18n::translate(locale, "preview.device.phone"),
            op_i18n::translate(locale, "preview.device.desktop"),
            op_i18n::translate(locale, "preview.device.canvas"),
        ],
        selected: preview.device,
        hover: preview.switcher_hover,
        pressed: preview.switcher_pressed,
    };
    let mut cx = PaintCx { backend };
    switcher.paint(&mut cx, canvas_rect, theme);
}

pub fn preview_switcher_press_free(
    state: &mut op_editor_core::EditorState,
    canvas_rect: Rect,
    point: Point2D,
) -> bool {
    let hit = PreviewDeviceSwitcher::hit_test(canvas_rect, point);
    state.editor_ui.preview.switcher_pressed = hit;
    hit.is_some()
}

pub fn preview_switcher_release_free(
    state: &mut op_editor_core::EditorState,
) -> Option<Option<PreviewDeviceKind>> {
    let pressed = state.editor_ui.preview.switcher_pressed.take()?;
    let activated = (state.editor_ui.preview.switcher_hover == Some(pressed)).then_some(pressed);
    Some(activated)
}

pub fn preview_switcher_hover_free(
    state: &mut op_editor_core::EditorState,
    canvas_rect: Rect,
    point: Point2D,
) -> bool {
    let hover = PreviewDeviceSwitcher::hit_test(canvas_rect, point);
    if state.editor_ui.preview.switcher_hover != hover {
        state.editor_ui.preview.switcher_hover = hover;
        return true;
    }
    false
}

pub fn paint_screen_switcher_free(
    state: &op_editor_core::EditorState,
    theme: &crate::Theme,
    backend: &mut dyn RenderBackend,
    canvas_rect: Rect,
    entries: &[(String, String)],
    active: Option<usize>,
) {
    let labels: Vec<String> = entries.iter().map(|(_, label)| label.clone()).collect();
    let switcher = ScreenSwitcherPills {
        labels: &labels,
        active,
        hover: state.editor_ui.preview.screen_switcher_hover,
    };
    let mut cx = PaintCx { backend };
    switcher.paint(&mut cx, canvas_rect, theme);
}

pub fn screen_switcher_press_free(
    state: &mut op_editor_core::EditorState,
    canvas_rect: Rect,
    count: usize,
    point: Point2D,
) -> bool {
    let hit = ScreenSwitcherPills::hit_test(canvas_rect, count, point);
    state.editor_ui.preview.screen_switcher_pressed = hit;
    hit.is_some()
}

pub fn screen_switcher_release_free(
    state: &mut op_editor_core::EditorState,
    entries: &[(String, String)],
) -> Option<Option<String>> {
    let pressed = state.editor_ui.preview.screen_switcher_pressed.take()?;
    let path = (state.editor_ui.preview.screen_switcher_hover == Some(pressed))
        .then(|| entries.get(pressed).map(|(p, _)| p.clone()))
        .flatten();
    Some(path)
}

pub fn screen_switcher_hover_free(
    state: &mut op_editor_core::EditorState,
    canvas_rect: Rect,
    count: usize,
    point: Point2D,
) -> bool {
    let hover = ScreenSwitcherPills::hit_test(canvas_rect, count, point);
    if state.editor_ui.preview.screen_switcher_hover != hover {
        state.editor_ui.preview.screen_switcher_hover = hover;
        return true;
    }
    false
}

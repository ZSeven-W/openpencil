//! Shared host-panel bridge traits for PropertyPanel action dispatch,
//! top-level accessibility tree hand-off, and common overlay press tiers.
//!
//! Pairs with [`host_surface_bridge`](super::host_surface_bridge) and
//! [`host_dispatch_bridge`](super::host_dispatch_bridge) so `op-host-native`
//! and `op-host-web` share one canonical orchestration path.

use op_editor_core::ui_draft::LayerContextTarget;
use op_editor_core::EditorState;

use crate::accessibility_regions::{self as a11y_regions, RegionPlacement};
use crate::widgets::host_dispatch_bridge::ImagePanelHostSurface;
use crate::widgets::host_surface_bridge::{
    EditorHostSurface, EditorHostSurfaceExt, ImageCropHostSurface,
};
use crate::widgets::layer_context_menu::LayerContextAction;
use crate::widgets::overlay_press_flow::{
    self, CollabPanelPressOutcome, ImportMenuPressOutcome, LocaleOverlayOutcome,
};
use crate::widgets::press_flow::{self, OpenLayerMenuPress};
use crate::widgets::property_panel_action::CodegenAction;
use crate::widgets::property_panel_dispatch::{
    self as prop_dispatch, PropertyActionContext, PropertyActionFollowUp, PropertyActionOutcome,
};
use crate::widgets::property_panel_dispatch_support as prop_support;
use crate::widgets::{LayerPanel, PropertyPanelAction};
use crate::{Point2D, Rect};

// =========================================================================
// 1. PropertyPanel action dispatch host bridge
// =========================================================================

/// Split mutable borrow returned by [`PropertyDispatchHostSurface::prop_split_dispatch_mut`].
pub type PropertyDispatchSplit<'a> = (
    &'a mut EditorState,
    &'a mut Option<op_editor_core::ImageAdjustmentField>,
    &'a mut Option<usize>,
);

pub trait PropertyDispatchHostSurface:
    EditorHostSurface + ImageCropHostSurface + ImagePanelHostSurface
{
    fn prop_collab_allows_action(&mut self, action: &PropertyPanelAction) -> bool {
        let _ = action;
        true
    }
    fn prop_fit_active_page_after_switch(&mut self);
    fn prop_resolved_selected_sizing_axis(&mut self, width_axis: bool) -> Option<f64>;
    fn prop_split_dispatch_mut(&mut self) -> PropertyDispatchSplit<'_>;
    fn prop_ensure_system_fonts_loaded(&mut self) {}
    fn prop_reveal_keyboard_owner(&mut self) {}
    fn prop_match_selected_image_aspect_ratio(&mut self);
    fn prop_commit_property_focus(&mut self);
    fn prop_apply_codegen_action(&mut self, action: CodegenAction);
}

pub trait PropertyDispatchHostExt: PropertyDispatchHostSurface {
    fn apply_property_action_shared(&mut self, action: PropertyPanelAction) {
        use crate::widgets::host_dispatch_bridge::ImagePanelHostExt;
        use crate::widgets::host_surface_bridge::ImageCropHostExt;

        if !self.prop_collab_allows_action(&action) {
            return;
        }
        self.img_commit_tile_scale_focus();
        let (document_before, resolved_sizing_fallback) =
            match prop_support::prepare_property_dispatch(self.host_editor_state_mut(), &action) {
                prop_support::PropertyDispatchPrep::InstanceLifecycle { page_switched } => {
                    if page_switched {
                        self.prop_fit_active_page_after_switch();
                    }
                    self.host_mark_dirty();
                    return;
                }
                prop_support::PropertyDispatchPrep::Ready {
                    document_before,
                    sizing_axis_horizontal,
                } => (
                    document_before,
                    sizing_axis_horizontal.and_then(|w| self.prop_resolved_selected_sizing_axis(w)),
                ),
            };
        let instance_scope = self
            .host_editor_state_mut()
            .begin_instance_write_for_anchor();
        let now_ms = self.host_now_ms();
        let outcome = {
            let (state, image_adjustment_drag, effect_radius_drag) = self.prop_split_dispatch_mut();
            prop_dispatch::apply_property_action(
                state,
                &action,
                PropertyActionContext {
                    now_ms,
                    resolved_sizing_fallback,
                    image_adjustment_drag,
                    effect_radius_drag,
                },
            )
        };
        match outcome {
            PropertyActionOutcome::Handled => {}
            PropertyActionOutcome::FollowUp(PropertyActionFollowUp::EnterImageCropEdit) => {
                let _ = self.enter_selected_image_crop_edit();
            }
            PropertyActionOutcome::FollowUp(PropertyActionFollowUp::ExitImageCropEdit) => {
                let _ = self.exit_image_crop_edit();
            }
            PropertyActionOutcome::FollowUp(PropertyActionFollowUp::EnsureSystemFontsLoaded) => {
                self.prop_ensure_system_fonts_loaded();
            }
            PropertyActionOutcome::HostOwned => {
                use PropertyPanelAction as A;
                match action {
                    A::MatchImageAspectRatio => self.prop_match_selected_image_aspect_ratio(),
                    A::ToggleImageSearchPopover => self.toggle_image_search_popover(),
                    A::ToggleImageGeneratePopover => self.toggle_image_generate_popover(),
                    A::RunImageSearch => self.run_image_search(),
                    A::SelectImageSearchResult(idx) => self.select_image_search_result(idx),
                    A::RunImageGenerate => self.run_image_generate(),
                    A::ApplyGeneratedImage => self.apply_generated_image(),
                    A::RetryImageGenerate => self.retry_image_generate(),
                    A::OpenImageGenSettings => self.open_image_gen_settings(),
                    A::FocusEffectParam {
                        effect,
                        field,
                        value,
                    } => {
                        self.prop_commit_property_focus();
                        prop_dispatch::focus_effect_param(
                            self.host_editor_state_mut(),
                            effect,
                            field,
                            value,
                            now_ms,
                        );
                    }
                    A::Codegen(codegen_action) => self.prop_apply_codegen_action(codegen_action),
                    _ => {}
                }
            }
        }
        prop_support::finish_property_dispatch(
            self.host_editor_state_mut(),
            instance_scope,
            document_before,
        );
        self.prop_reveal_keyboard_owner();
        self.host_mark_dirty();
    }
}

impl<T: PropertyDispatchHostSurface + ?Sized> PropertyDispatchHostExt for T {}

// =========================================================================
// 2. Accessibility region & Layer-3 Canvas SceneNode host bridge
// =========================================================================

pub trait A11yHostSurface: EditorHostSurface {
    fn a11y_region_placement(&self, viewport_w: f32, viewport_h: f32) -> RegionPlacement;
    fn a11y_layer_panel(&self) -> LayerPanel;
    fn a11y_record_viewport(&mut self, _viewport_w: f32, _viewport_h: f32) {}
    fn a11y_allow_target(&self, _target: u64) -> bool {
        true
    }
    fn a11y_mark_action_dirty(&mut self) {
        self.host_mark_dirty();
    }
}

pub trait A11yHostExt: A11yHostSurface {
    fn host_accessibility_tree_update(
        &mut self,
        viewport_width: f32,
        viewport_height: f32,
    ) -> accesskit::TreeUpdate {
        self.host_refresh_layout_scene();
        self.a11y_record_viewport(viewport_width, viewport_height);
        let placement = self.a11y_region_placement(viewport_width, viewport_height);
        let layer_panel = self.a11y_layer_panel();
        a11y_regions::editor_tree_update(
            self.host_editor_state(),
            self.host_layout_scene(),
            &layer_panel,
            self.host_now_ms(),
            placement,
        )
    }

    fn host_apply_a11y_action(&mut self, target: u64, is_focus: bool) -> bool {
        if !self.a11y_allow_target(target) {
            return false;
        }
        self.host_refresh_layout_scene();
        let now_ms = self.host_now_ms();
        let (state, scene) = self.host_state_and_scene_mut();
        if a11y_regions::apply_region_action_with_scene(state, scene, target, is_focus, now_ms) {
            self.a11y_mark_action_dirty();
            true
        } else {
            false
        }
    }
}

impl<T: A11yHostSurface + ?Sized> A11yHostExt for T {}

// =========================================================================
// 3. Common overlay press-tier helpers (Tier 1 & Tier 2/3)
// =========================================================================

pub trait OverlayTiersHostSurface: EditorHostSurface {
    fn tier_toast_rect(&self) -> Option<Rect>;
    fn tier_close_image_popovers(&mut self);
    fn tier_blur_text_inputs(&mut self);
    fn tier_dispatch_missing_fonts(
        &mut self,
        panel_rect: Rect,
        viewport: Rect,
        point: Point2D,
    ) -> bool;
    fn tier_dispatch_design_md(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool;
    fn tier_dispatch_icon_picker(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool;
    fn tier_dispatch_scene_template(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool;
    fn tier_dispatch_prompt_center(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool;
    fn tier_dispatch_component_browser(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool;
    fn tier_dispatch_agent_settings(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool;
    fn tier_dispatch_color_picker(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool;
    fn tier_dispatch_git_modal_popover(&mut self, _x: f32, _y: f32, _vw: f32, _vh: f32) -> bool {
        false
    }
    fn tier_dispatch_path_anchor_menu(&mut self, x: f32, y: f32) -> bool;
    fn tier_dispatch_layer_context_action(
        &mut self,
        action: LayerContextAction,
        target: LayerContextTarget,
    );
    fn tier_dispatch_shape_picker(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool;
    fn tier_dispatch_file_menu(&mut self, x: f32, y: f32, vw: f32);
    fn tier_dispatch_export_quick_menu(&mut self, x: f32, y: f32, vw: f32);
    fn tier_dispatch_slides_panel(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool;
    fn tier_dispatch_figma_import(&mut self, x: f32, y: f32, vw: f32, vh: f32);
    fn tier_dispatch_login_modal(&mut self, x: f32, y: f32, vw: f32, vh: f32);
    fn tier_dispatch_account_menu(&mut self, x: f32, y: f32, vw: f32, vh: f32);
    fn tier_import_menu_anchor(&mut self, vw: f32, vh: f32) -> (Rect, Rect);
    fn tier_open_figma_import(&mut self);
    fn tier_open_html_import(&mut self);
    fn tier_copy_collab_invite(&mut self, invite: String);
    fn tier_locale_picker_rect(&mut self, vw: f32) -> Rect;
    fn tier_login_modal_allowed(&self) -> bool;
    fn tier_collab_desktop_mode(&self) -> bool;
}

pub trait OverlayTiersHostExt: OverlayTiersHostSurface {
    fn press_topmost_overlay_tiers_shared(
        &mut self,
        x: f32,
        y: f32,
        vw: f32,
        vh: f32,
    ) -> Option<bool> {
        let point = Point2D::new(x, y);
        if let Some(panel_rect) =
            overlay_press_flow::missing_fonts_modal_rect(self.host_editor_state(), vw, vh)
        {
            if self.tier_dispatch_missing_fonts(panel_rect, Rect::xywh(0.0, 0.0, vw, vh), point) {
                self.tier_close_image_popovers();
                return Some(true);
            }
        }
        let toast_rect = self.tier_toast_rect();
        let now_ms = self.host_now_ms();
        if overlay_press_flow::press_topmost_notices(
            self.host_editor_state_mut(),
            toast_rect,
            point,
            vw,
            vh,
            now_ms,
        ) {
            self.host_mark_dirty();
            return Some(true);
        }
        if self.dispatch_html_import_diagnostics_press(x, y, vw, vh) {
            self.tier_close_image_popovers();
            return Some(true);
        }
        if self.press_comment_popover(x, y) {
            return Some(true);
        }
        if self.tier_dispatch_design_md(x, y, vw, vh)
            || self.tier_dispatch_icon_picker(x, y, vw, vh)
        {
            self.tier_close_image_popovers();
            return Some(true);
        }
        if self.tier_dispatch_scene_template(x, y, vw, vh) {
            return Some(true);
        }
        if self.tier_dispatch_prompt_center(x, y, vw, vh)
            || self.tier_dispatch_component_browser(x, y, vw, vh)
            || (self.host_editor_state().editor_ui.agent_settings_open
                && self.tier_dispatch_agent_settings(x, y, vw, vh))
            || self.tier_dispatch_color_picker(x, y, vw, vh)
            || self.tier_dispatch_git_modal_popover(x, y, vw, vh)
        {
            self.tier_close_image_popovers();
            return Some(true);
        }
        if self.tier_dispatch_path_anchor_menu(x, y) {
            return Some(true);
        }
        if let Some(press) =
            press_flow::press_open_layer_context_menu(self.host_editor_state(), point)
        {
            match press {
                OpenLayerMenuPress::Action { action, target } => {
                    self.tier_dispatch_layer_context_action(action, target);
                    self.host_editor_state_mut().editor_ui.layer_context_menu = None;
                    self.host_mark_dirty();
                }
                OpenLayerMenuPress::Swallow => {}
                OpenLayerMenuPress::Outside => {
                    self.tier_blur_text_inputs();
                    self.host_editor_state_mut().editor_ui.layer_context_menu = None;
                    self.host_mark_dirty();
                }
            }
            return Some(true);
        }
        None
    }

    fn press_collab_overlay_tier(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> Option<bool> {
        let desktop = self.tier_collab_desktop_mode();
        let outcome = overlay_press_flow::press_collab_panel(
            self.host_editor_state_mut(),
            Point2D::new(x, y),
            vw,
            vh,
            desktop,
        )?;
        match outcome {
            CollabPanelPressOutcome::InsideHandled => {}
            CollabPanelPressOutcome::CopyText(invite) => self.tier_copy_collab_invite(invite),
            CollabPanelPressOutcome::ClosedOutside => self.tier_blur_text_inputs(),
        }
        self.host_mark_dirty();
        Some(true)
    }

    fn press_import_menu_tier(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> Option<bool> {
        if !self.host_editor_state().editor_ui.import_menu_open {
            return None;
        }
        let (anchor, viewport) = self.tier_import_menu_anchor(vw, vh);
        match overlay_press_flow::press_import_menu(
            self.host_editor_state_mut(),
            anchor,
            viewport,
            Point2D::new(x, y),
        ) {
            ImportMenuPressOutcome::Swallow => return Some(true),
            ImportMenuPressOutcome::OpenFigma => self.tier_open_figma_import(),
            ImportMenuPressOutcome::OpenHtml => self.tier_open_html_import(),
            ImportMenuPressOutcome::ClosedOutside => self.tier_blur_text_inputs(),
        }
        self.host_mark_dirty();
        Some(true)
    }

    fn press_locale_picker_overlay(&mut self, x: f32, y: f32, viewport_width: f32) -> Option<bool> {
        if !self.host_editor_state().editor_ui.locale_picker.open {
            return None;
        }
        let panel_rect = self.tier_locale_picker_rect(viewport_width);
        match overlay_press_flow::press_locale_picker_overlay(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
        ) {
            LocaleOverlayOutcome::Inactive => None,
            LocaleOverlayOutcome::Swallow => Some(true),
            LocaleOverlayOutcome::Selected => {
                self.host_mark_dirty();
                Some(true)
            }
            LocaleOverlayOutcome::ClosedOutside => {
                self.tier_blur_text_inputs();
                self.host_mark_dirty();
                Some(true)
            }
        }
    }

    fn press_modal_menus_tier(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> Option<bool> {
        let point = Point2D::new(x, y);
        if self.tier_dispatch_shape_picker(x, y, vw, vh) {
            return Some(true);
        }
        if self.host_editor_state().editor_ui.file_menu_open {
            self.tier_close_image_popovers();
            self.tier_dispatch_file_menu(x, y, vw);
            return Some(true);
        }
        if self.host_editor_state().editor_ui.export_quick_menu_open {
            self.tier_close_image_popovers();
            self.tier_dispatch_export_quick_menu(x, y, vw);
            return Some(true);
        }
        if self
            .host_editor_state()
            .editor_ui
            .slides_panel
            .export_menu_open
            && self.tier_dispatch_slides_panel(x, y, vw, vh)
        {
            return Some(true);
        }
        if let Some(needs_blur) = overlay_press_flow::press_export_dialog_overlay(
            self.host_editor_state_mut(),
            point,
            vw,
            vh,
        ) {
            self.tier_close_image_popovers();
            if needs_blur {
                self.tier_blur_text_inputs();
            }
            self.host_mark_dirty();
            return Some(true);
        }
        if self.host_editor_state().editor_ui.figma_import_open {
            self.tier_close_image_popovers();
            self.tier_dispatch_figma_import(x, y, vw, vh);
            return Some(true);
        }
        if self.tier_login_modal_allowed() && self.host_editor_state().editor_ui.login_modal_open {
            self.tier_close_image_popovers();
            self.tier_dispatch_login_modal(x, y, vw, vh);
            return Some(true);
        }
        if self.host_editor_state().editor_ui.account_ui_available
            && self.host_editor_state().editor_ui.account_menu_open
        {
            self.tier_close_image_popovers();
            self.tier_dispatch_account_menu(x, y, vw, vh);
            return Some(true);
        }
        None
    }
}

impl<T: OverlayTiersHostSurface + ?Sized> OverlayTiersHostExt for T {}

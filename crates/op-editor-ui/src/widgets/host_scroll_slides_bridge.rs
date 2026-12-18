//! Shared scroll and slides-panel host bridge traits driving both
//! `op-host-native` and `op-host-web`.

use op_editor_core::LeftPanelTab;

use super::host_surface_bridge::{EditorHostSurface, EditorHostSurfaceExt};
use super::missing_fonts_flow as fonts_flow;
use super::slides_panel_flow::{self, SlidesFrame, SlidesRelease};
use super::{press_flow, scroll_flow, LayerPanel, PropertyPanel, SlidesPanelTabs, TOP_BAR_HEIGHT};
use crate::{Point2D, Rect};

pub use super::host_picker_bridge::{OverlayPickerHostExt, OverlayPickerHostSurface};

/// Host hooks for shared wheel/trackpad scroll routing across side panels,
/// floating pickers, and the layer/property rails.
pub trait ScrollHostSurface: EditorHostSurface {
    fn scroll_variables_panel_rect(&self, vw: f32, vh: f32) -> Option<Rect>;
    fn scroll_locale_picker_rect(&mut self, vw: f32) -> Rect;
    fn scroll_slides_panel(
        &mut self,
        point: Point2D,
        delta_y: f32,
        vw: f32,
        vh: f32,
    ) -> Option<bool>;
    fn scroll_layers_visible(&self) -> bool;
    fn scroll_layers_content_rect(&self, vw: f32, vh: f32) -> Rect;
    fn scroll_layer_panel(&self) -> LayerPanel;
    fn scroll_last_viewport_w(&self) -> f32;
}

pub trait ScrollHostExt: ScrollHostSurface {
    fn scroll_variables_wheel(
        &mut self,
        point: Point2D,
        dy: f32,
        shift: bool,
        viewport: (f32, f32),
    ) -> bool {
        let delta = if shift {
            Point2D::new(dy, 0.0)
        } else {
            Point2D::new(0.0, dy)
        };
        self.try_scroll_variables_panel_shared(point.x, point.y, delta, viewport.0, viewport.1)
    }

    fn drag_variable_columns(&mut self, x: f32, vw: f32, vh: f32) -> bool {
        let Some(grab) = self.host_editor_state().editor_ui.variables_column_drag else {
            return false;
        };
        let Some(rect) = self.scroll_variables_panel_rect(vw, vh) else {
            self.host_editor_state_mut().editor_ui.variables_column_drag = None;
            return false;
        };
        let state = self.host_editor_state_mut();
        let panel = super::variables_panel::VariablesPanel::for_editor(state);
        panel.columns(rect).drag(state, x, grab);
        self.host_mark_dirty();
        true
    }

    fn try_scroll_variables_panel_shared(
        &mut self,
        x: f32,
        y: f32,
        delta: Point2D,
        vw: f32,
        vh: f32,
    ) -> bool {
        let panel_rect = self.scroll_variables_panel_rect(vw, vh);
        let Some(dirty) = scroll_flow::scroll_variables_panel(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
            delta,
        ) else {
            return false;
        };
        if dirty {
            self.host_mark_dirty();
        }
        true
    }

    fn try_scroll_design_md_panel_shared(
        &mut self,
        x: f32,
        y: f32,
        dy: f32,
        vw: f32,
        vh: f32,
    ) -> bool {
        let panel_rect = self.design_md_panel_rect(vw, vh);
        let Some(dirty) = scroll_flow::scroll_design_md_panel(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
            dy,
        ) else {
            return false;
        };
        if dirty {
            self.host_mark_dirty();
        }
        true
    }

    fn try_scroll_locale_picker_shared(&mut self, x: f32, y: f32, dy: f32, vw: f32) -> bool {
        let picker_rect = self.scroll_locale_picker_rect(vw);
        let Some(dirty) = scroll_flow::scroll_locale_picker(
            self.host_editor_state_mut(),
            picker_rect,
            Point2D::new(x, y),
            dy,
        ) else {
            return false;
        };
        if dirty {
            self.host_mark_dirty();
        }
        true
    }

    fn try_scroll_icon_picker_shared(&mut self, x: f32, y: f32, dy: f32, vw: f32, vh: f32) -> bool {
        let panel_rect = self.icon_picker_panel_rect(vw, vh);
        let Some(dirty) = scroll_flow::scroll_icon_picker(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
            dy,
        ) else {
            return false;
        };
        if dirty {
            self.host_mark_dirty();
        }
        true
    }

    fn try_scroll_scene_template_center_shared(
        &mut self,
        x: f32,
        y: f32,
        dy: f32,
        vw: f32,
        vh: f32,
    ) -> bool {
        let Some(panel_rect) = self.scene_template_panel_rect(vw, vh) else {
            return false;
        };
        let Some(dirty) = press_flow::scroll_scene_template_center(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
            dy,
        ) else {
            return false;
        };
        if dirty {
            self.host_mark_dirty();
        }
        true
    }

    fn try_scroll_prompt_center_shared(
        &mut self,
        x: f32,
        y: f32,
        dy: f32,
        vw: f32,
        vh: f32,
    ) -> bool {
        let panel_rect = self.prompt_center_panel_rect(vw, vh);
        let Some(dirty) = scroll_flow::scroll_prompt_center(
            self.host_editor_state_mut(),
            panel_rect,
            Point2D::new(x, y),
            dy,
        ) else {
            return false;
        };
        if dirty {
            self.host_mark_dirty();
        }
        true
    }

    fn try_scroll_missing_fonts_picker_shared(
        &mut self,
        x: f32,
        y: f32,
        dy: f32,
        vw: f32,
        vh: f32,
    ) -> bool {
        let Some(changed) =
            fonts_flow::scroll_picker(self.host_editor_state_mut(), x, y, dy, vw, vh)
        else {
            return false;
        };
        if changed {
            self.host_mark_dirty();
        }
        true
    }

    fn try_scroll_property_panel_2d_shared(
        &mut self,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        vw: f32,
        vh: f32,
    ) -> bool {
        let Some(panel) = PropertyPanel::for_selection(self.host_editor_state()) else {
            return false;
        };
        let pw = self.host_editor_state().editor_ui.property_panel_width;
        let property_rect = Rect {
            origin: Point2D::new(vw - pw, TOP_BAR_HEIGHT),
            size: Point2D::new(pw, (vh - TOP_BAR_HEIGHT).max(0.0)),
        };
        let Some(dirty) = scroll_flow::scroll_property_panel_with_popovers_2d(
            self.host_editor_state_mut(),
            &panel,
            property_rect,
            Point2D::new(x, y),
            dx,
            dy,
        ) else {
            return false;
        };
        if dirty {
            self.host_mark_dirty();
        }
        true
    }

    fn try_scroll_layer_panel_shared(
        &mut self,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        vw: f32,
        vh: f32,
    ) -> bool {
        if !self.scroll_layers_visible() {
            return false;
        }
        let last_vw = self.scroll_last_viewport_w();
        if let Some(dirty) = self.scroll_slides_panel(Point2D::new(x, y), dy, last_vw, vh) {
            if dirty {
                self.host_mark_dirty();
            }
            return true;
        }
        let rect = self.scroll_layers_content_rect(vw, vh);
        let panel = self.scroll_layer_panel();
        let Some(dirty) = scroll_flow::scroll_layer_panel(
            self.host_editor_state_mut(),
            &panel,
            rect,
            Point2D::new(x, y),
            dx,
            dy,
        ) else {
            return false;
        };
        if dirty {
            self.host_mark_dirty();
        }
        true
    }
}

impl<T: ScrollHostSurface + ?Sized> ScrollHostExt for T {}

/// Host hooks for the shared slides-panel press, hover, release, and scroll
/// lifecycle.
pub trait SlidesPanelHostSurface: EditorHostSurface {
    fn slides_resolve_frame(&mut self, vw: f32, vh: f32) -> Option<SlidesFrame>;
    fn slides_resolve_tab_row(&self, vw: f32, vh: f32) -> Option<SlidesPanelTabs>;
    fn slides_frame_board(&mut self, board_id: &str, vw: f32, vh: f32);
    fn slides_apply_reorder(&mut self, board_id: &str, to: usize);
    fn slides_select_tab(&mut self, tab: LeftPanelTab);
    fn slides_enter_present(&mut self, vw: f32, vh: f32, index: usize);
}

pub trait SlidesPanelHostExt: SlidesPanelHostSurface {
    fn slides_panel_press_shared(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        let slides = self.slides_resolve_frame(vw, vh);
        let tabs = slides
            .is_none()
            .then(|| self.slides_resolve_tab_row(vw, vh))
            .flatten();
        if !slides_panel_flow::press_panel_or_tabs(
            self.host_editor_state_mut(),
            slides.as_ref(),
            tabs.as_ref(),
            Point2D::new(x, y),
        ) {
            return false;
        }
        self.host_mark_dirty();
        true
    }

    fn slides_panel_hover_shared(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> (bool, bool) {
        let slides = self.slides_resolve_frame(vw, vh);
        let tabs = slides
            .is_none()
            .then(|| self.slides_resolve_tab_row(vw, vh))
            .flatten();
        let (owns, changed) = slides_panel_flow::hover_panel_or_tabs(
            self.host_editor_state_mut(),
            slides.as_ref(),
            tabs.as_ref(),
            Point2D::new(x, y),
        );
        if changed {
            self.host_mark_dirty();
        }
        (owns, changed)
    }

    fn slides_panel_release_shared(&mut self, vw: f32, vh: f32) -> bool {
        if self
            .host_editor_state()
            .editor_ui
            .slides_panel
            .pressed
            .is_none()
        {
            return false;
        }
        let mut current = 0;
        let outcome = match self.slides_resolve_frame(vw, vh) {
            Some(slides) => {
                current = slides.active.unwrap_or(0);
                let outcome =
                    slides_panel_flow::release(self.host_editor_state_mut(), &slides.layout);
                if let SlidesRelease::Activate(index) = outcome {
                    if let Some(chip) = slides.chips.get(index) {
                        self.slides_frame_board(&chip.id.clone(), vw, vh);
                    }
                }
                if let SlidesRelease::Reorder { from, to } = outcome {
                    if let Some(chip) = slides.chips.get(from) {
                        self.slides_apply_reorder(&chip.id.clone(), to);
                    }
                }
                outcome
            }
            None => slides_panel_flow::tab_release(self.host_editor_state_mut()),
        };
        match outcome {
            SlidesRelease::Idle => false,
            SlidesRelease::SelectTab(tab) => {
                self.slides_select_tab(tab);
                self.host_mark_dirty();
                true
            }
            SlidesRelease::Present | SlidesRelease::PresentFromStart => {
                self.slides_enter_present(
                    vw,
                    vh,
                    if outcome == SlidesRelease::Present {
                        current
                    } else {
                        0
                    },
                );
                self.host_mark_dirty();
                true
            }
            SlidesRelease::Cancelled
            | SlidesRelease::ToggleExportMenu
            | SlidesRelease::ExportAllSlides
            | SlidesRelease::ExportSelectedSlides
            | SlidesRelease::Activate(_)
            | SlidesRelease::Reorder { .. } => {
                self.host_mark_dirty();
                true
            }
        }
    }

    fn slides_panel_scroll_shared(
        &mut self,
        point: Point2D,
        delta_y: f32,
        vw: f32,
        vh: f32,
    ) -> Option<bool> {
        let slides = self.slides_resolve_frame(vw, vh)?;
        slides_panel_flow::scroll(
            self.host_editor_state_mut(),
            Some(&slides.layout),
            point,
            delta_y,
        )
    }
}

impl<T: SlidesPanelHostSurface + ?Sized> SlidesPanelHostExt for T {}

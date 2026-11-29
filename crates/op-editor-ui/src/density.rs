//! Adaptive density and UI accessibility preference tokens (spec §4.6.3 / §4.7 / §5).
//!
//! `Density::{Compact, Default, Touch}` lets `op-editor-ui` widgets and upcoming
//! `jian-kit` panels switch cleanly between dense desktop inspector layouts,
//! standard desktop chrome, and touch-friendly phone/tablet hit targets
//! (`>= 44px` control hit area, `22px` canvas handle touch radius).

use op_editor_core::editor_ui_state::EditorUiState;
use op_editor_core::size_class::EditorSizeClass;
use op_editor_core::EditorState;

use crate::{Point2D, PointerKind, Rect};

/// Minimum touch control hit target in logical pixels (spec §4.6.3 / HIG / Material).
pub const TOUCH_MIN_HIT_TARGET_PX: f32 = 44.0;
/// Canvas selection/transform handle touch hit radius in logical pixels (spec §4.6.3).
pub const TOUCH_CANVAS_HANDLE_RADIUS_PX: f32 = 22.0;
/// Minimum allowed text scale factor multiplier.
pub const MIN_TEXT_SCALE_FACTOR: f32 = 0.75;
/// Maximum allowed text scale factor multiplier.
pub const MAX_TEXT_SCALE_FACTOR: f32 = 2.5;

/// Adaptive UI layout and hit-testing density tier.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum Density {
    /// Dense desktop inspector layout (compact rows, smaller hit padding).
    Compact,
    /// Standard desktop pointer layout (default).
    #[default]
    Default,
    /// Touch-optimized layout (`>= 44px` hit targets, `22px` canvas handle radius).
    Touch,
}

/// Concrete spacing, control sizing, and hit-target metrics for a [`Density`] tier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DensityMetrics {
    /// Minimum interactive hit target width and height in logical pixels.
    pub min_hit_target_px: f32,
    /// Standard list/tree/menu row height in logical pixels.
    pub row_height_px: f32,
    /// Standard button/input control height in logical pixels.
    pub control_height_px: f32,
    /// Circular hit-test radius for canvas transform/path/arc handles in logical pixels.
    pub canvas_handle_hit_radius_px: f32,
    /// Visual handle half-size / radius painted on canvas in logical pixels.
    pub canvas_handle_visual_radius_px: f32,
    /// Standard panel interior padding in logical pixels.
    pub panel_padding_px: f32,
    /// Standard gap between adjacent controls in logical pixels.
    pub item_gap_px: f32,
    /// Standard chrome icon glyph size in logical pixels.
    pub icon_size_px: f32,
    /// Scrollbar thumb/track interactive hit width in logical pixels.
    pub scrollbar_hit_width_px: f32,
}

impl Density {
    /// Dynamically resolve UI density from viewport `size_class`, live `pointer`
    /// kind, and host touch-chrome mode (spec §4.6.3).
    pub const fn from_layout(
        size_class: EditorSizeClass,
        pointer: PointerKind,
        touch_chrome: bool,
    ) -> Self {
        if touch_chrome
            || matches!(pointer, PointerKind::Touch)
            || matches!(size_class, EditorSizeClass::Compact)
        {
            Self::Touch
        } else {
            Self::Default
        }
    }

    /// Derive the active density tier from [`EditorUiState`].
    pub fn from_editor_ui(ui: &EditorUiState) -> Self {
        let pointer = if ui.touch {
            PointerKind::Touch
        } else {
            PointerKind::Mouse
        };
        Self::from_layout(ui.size_class, pointer, ui.touch_chrome())
    }

    /// Derive the active density tier from [`EditorState`].
    pub fn from_editor(state: &EditorState) -> Self {
        Self::from_editor_ui(&state.editor_ui)
    }

    /// Return the canonical [`DensityMetrics`] for this tier.
    pub const fn metrics(self) -> DensityMetrics {
        match self {
            Self::Compact => DensityMetrics {
                min_hit_target_px: 24.0,
                row_height_px: 24.0,
                control_height_px: 24.0,
                canvas_handle_hit_radius_px: 8.0,
                canvas_handle_visual_radius_px: 4.0,
                panel_padding_px: 8.0,
                item_gap_px: 4.0,
                icon_size_px: 14.0,
                scrollbar_hit_width_px: 8.0,
            },
            Self::Default => DensityMetrics {
                min_hit_target_px: 32.0,
                row_height_px: 28.0,
                control_height_px: 28.0,
                canvas_handle_hit_radius_px: 10.0,
                canvas_handle_visual_radius_px: 4.5,
                panel_padding_px: 12.0,
                item_gap_px: 6.0,
                icon_size_px: 16.0,
                scrollbar_hit_width_px: 10.0,
            },
            Self::Touch => DensityMetrics {
                min_hit_target_px: TOUCH_MIN_HIT_TARGET_PX,
                row_height_px: TOUCH_MIN_HIT_TARGET_PX,
                control_height_px: TOUCH_MIN_HIT_TARGET_PX,
                canvas_handle_hit_radius_px: TOUCH_CANVAS_HANDLE_RADIUS_PX,
                canvas_handle_visual_radius_px: 6.0,
                panel_padding_px: 16.0,
                item_gap_px: 10.0,
                icon_size_px: 20.0,
                scrollbar_hit_width_px: 18.0,
            },
        }
    }

    /// Whether this density tier is touch-sized (`Density::Touch`).
    pub const fn is_touch(self) -> bool {
        matches!(self, Self::Touch)
    }

    /// Convert this OpenPencil [`Density`] tier to [`jian_kit::Density`].
    pub const fn to_jian_kit_density(self) -> jian_kit::Density {
        match self {
            Self::Compact => jian_kit::Density::Compact,
            Self::Default => jian_kit::Density::Default,
            Self::Touch => jian_kit::Density::Touch,
        }
    }

    /// Convert a [`jian_kit::Density`] tier back to OpenPencil [`Density`].
    pub const fn from_jian_kit_density(density: jian_kit::Density) -> Self {
        match density {
            jian_kit::Density::Compact => Self::Compact,
            jian_kit::Density::Default => Self::Default,
            jian_kit::Density::Touch => Self::Touch,
        }
    }
}

impl DensityMetrics {
    /// Symmetrically expand a visual control rectangle so its hit area is at
    /// least `min_hit_target_px × min_hit_target_px`, preserving its center.
    pub fn expand_hit_rect(&self, visual: Rect) -> Rect {
        let target_w = visual.size.x.max(self.min_hit_target_px);
        let target_h = visual.size.y.max(self.min_hit_target_px);
        let dx = (target_w - visual.size.x) * 0.5;
        let dy = (target_h - visual.size.y) * 0.5;
        Rect {
            origin: Point2D::new(visual.origin.x - dx, visual.origin.y - dy),
            size: Point2D::new(target_w, target_h),
        }
    }

    /// Circular hit test for a canvas transform/anchor handle centered at `center`.
    pub fn hit_test_handle(&self, center: Point2D, pointer: Point2D) -> bool {
        let dx = pointer.x - center.x;
        let dy = pointer.y - center.y;
        let r = self.canvas_handle_hit_radius_px;
        dx * dx + dy * dy <= r * r
    }

    /// Scale a base typography size by a clamped accessibility `text_scale_factor`.
    pub fn scale_text_size(&self, base_px: f32, text_scale_factor: f32) -> f32 {
        let factor = if text_scale_factor.is_finite() {
            text_scale_factor.clamp(MIN_TEXT_SCALE_FACTOR, MAX_TEXT_SCALE_FACTOR)
        } else {
            1.0
        };
        (base_px.max(1.0) * factor).max(1.0)
    }
}

/// Platform-derived UI density and accessibility preferences (spec §4.6.3 / §4.7).
///
/// Mirrors `jian-a11y`'s `A11yPreferences` (`prefers_reduced_motion`,
/// `prefers_high_contrast`, `text_scale_factor`) alongside [`Density`] so
/// `op-editor-ui` and Wave 5b `jian-kit` views share one preference bundle.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UiPreferences {
    pub density: Density,
    pub prefers_high_contrast: bool,
    pub prefers_reduced_motion: bool,
    pub text_scale_factor: f32,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            density: Density::Default,
            prefers_high_contrast: false,
            prefers_reduced_motion: false,
            text_scale_factor: 1.0,
        }
    }
}

impl UiPreferences {
    /// Derive current preferences from [`EditorUiState`].
    pub fn from_editor_ui(ui: &EditorUiState) -> Self {
        Self {
            density: Density::from_editor_ui(ui),
            prefers_high_contrast: false,
            prefers_reduced_motion: ui.reduced_motion,
            text_scale_factor: 1.0,
        }
    }

    /// Return the clamped accessibility text scale factor.
    pub fn clamped_text_scale(&self) -> f32 {
        if self.text_scale_factor.is_finite() {
            self.text_scale_factor
                .clamp(MIN_TEXT_SCALE_FACTOR, MAX_TEXT_SCALE_FACTOR)
        } else {
            1.0
        }
    }

    /// Convenience accessor for the active [`DensityMetrics`].
    pub const fn metrics(&self) -> DensityMetrics {
        self.density.metrics()
    }

    /// Convert the density tier inside these preferences to [`jian_kit::Density`].
    pub const fn to_jian_kit_density(&self) -> jian_kit::Density {
        self.density.to_jian_kit_density()
    }

    /// Convert accessibility preferences into [`jian_ui::A11yPreferences`].
    pub fn to_jian_a11y_preferences(&self) -> jian_ui::A11yPreferences {
        jian_ui::A11yPreferences {
            prefers_reduced_motion: self.prefers_reduced_motion,
            prefers_high_contrast: self.prefers_high_contrast,
            text_scale_factor: self.clamped_text_scale(),
        }
    }

    /// Resolve a [`jian_kit::Theme`] for `mode` honoring these density and
    /// high-contrast preferences.
    pub fn to_jian_kit_theme(&self, mode: op_editor_core::ThemeMode) -> jian_kit::Theme {
        crate::Theme::for_mode(mode, self.prefers_high_contrast)
            .to_jian_kit_theme(self.density, self.prefers_high_contrast)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_density_enforces_spec_hit_targets_and_canvas_handle_radius() {
        let touch = Density::Touch.metrics();
        assert!(
            touch.min_hit_target_px >= 44.0,
            "Touch hit target must be >= 44px, got {}",
            touch.min_hit_target_px
        );
        assert!(touch.row_height_px >= 44.0);
        assert!(touch.control_height_px >= 44.0);
        assert_eq!(touch.canvas_handle_hit_radius_px, 22.0);
    }

    #[test]
    fn density_tiers_are_strictly_ordered() {
        let compact = Density::Compact.metrics();
        let default = Density::Default.metrics();
        let touch = Density::Touch.metrics();
        assert!(compact.min_hit_target_px < default.min_hit_target_px);
        assert!(default.min_hit_target_px < touch.min_hit_target_px);
        assert!(compact.canvas_handle_hit_radius_px < default.canvas_handle_hit_radius_px);
        assert!(default.canvas_handle_hit_radius_px < touch.canvas_handle_hit_radius_px);
    }

    #[test]
    fn from_layout_hot_switches_between_desktop_and_touch() {
        assert_eq!(
            Density::from_layout(EditorSizeClass::Expanded, PointerKind::Mouse, false),
            Density::Default
        );
        assert_eq!(
            Density::from_layout(EditorSizeClass::Expanded, PointerKind::Pen, false),
            Density::Default
        );
        assert_eq!(
            Density::from_layout(EditorSizeClass::Expanded, PointerKind::Touch, false),
            Density::Touch
        );
        assert_eq!(
            Density::from_layout(EditorSizeClass::Compact, PointerKind::Mouse, false),
            Density::Touch
        );
        assert_eq!(
            Density::from_layout(EditorSizeClass::Medium, PointerKind::Mouse, true),
            Density::Touch
        );
    }

    #[test]
    fn expand_hit_rect_preserves_center_and_enforces_minimum() {
        let touch = Density::Touch.metrics();
        let icon = Rect::xywh(100.0, 200.0, 20.0, 20.0);
        let expanded = touch.expand_hit_rect(icon);
        assert_eq!(expanded.size.x, 44.0);
        assert_eq!(expanded.size.y, 44.0);
        assert_eq!(expanded.origin.x + expanded.size.x * 0.5, 110.0);
        assert_eq!(expanded.origin.y + expanded.size.y * 0.5, 210.0);

        // Already larger controls are left untouched.
        let wide = Rect::xywh(10.0, 20.0, 120.0, 48.0);
        assert_eq!(touch.expand_hit_rect(wide), wide);
    }

    #[test]
    fn handle_hit_test_respects_touch_22px_radius() {
        let touch = Density::Touch.metrics();
        let desktop = Density::Default.metrics();
        let center = Point2D::new(100.0, 100.0);
        let finger = Point2D::new(121.0, 100.0);
        assert!(touch.hit_test_handle(center, finger));
        assert!(!desktop.hit_test_handle(center, finger));
        assert!(!touch.hit_test_handle(center, Point2D::new(123.0, 100.0)));
    }

    #[test]
    fn text_scale_factor_is_safely_clamped() {
        let m = Density::Default.metrics();
        assert_eq!(m.scale_text_size(14.0, 1.5), 21.0);
        assert_eq!(m.scale_text_size(14.0, 0.1), 14.0 * MIN_TEXT_SCALE_FACTOR);
        assert_eq!(m.scale_text_size(14.0, 10.0), 14.0 * MAX_TEXT_SCALE_FACTOR);
        assert_eq!(m.scale_text_size(14.0, f32::NAN), 14.0);
    }
}

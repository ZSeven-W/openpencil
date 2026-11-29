//! Mobile browser `VisualViewport` keyboard inset and CSS `env(safe-area-inset-*)`
//! observation.
//!
//! Pure geometry and CSS parsing helpers run natively in unit tests; the DOM
//! probe (`MobileViewportObserver`) reads `window.visualViewport` and a hidden
//! CSS safe-area probe element in browsers.
#![cfg_attr(not(feature = "web"), allow(dead_code))]

use thiserror::Error;
use wasm_bindgen::JsCast;
use web_sys::{Document, HtmlElement, Window};

/// DOM id of the hidden safe-area CSS probe element.
pub const SAFE_AREA_PROBE_ID: &str = "op-safe-area-probe";

/// Hidden element style binding `padding-*` to `env(safe-area-inset-*)` so
/// `getComputedStyle` yields resolved CSS pixel insets on iOS/Android browsers.
pub const SAFE_AREA_PROBE_STYLE: &str = "position:fixed;top:0;left:0;width:0;height:0;\
visibility:hidden;pointer-events:none;margin:0;border:0;\
padding-top:env(safe-area-inset-top, 0px);\
padding-right:env(safe-area-inset-right, 0px);\
padding-bottom:env(safe-area-inset-bottom, 0px);\
padding-left:env(safe-area-inset-left, 0px);";

/// Sub-pixel browser rounding noise below 1 px is treated as zero occlusion.
const KEYBOARD_INSET_EPSILON_PX: f64 = 1.0;

/// Safe-area insets in logical CSS pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SafeAreaInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

/// Snapshot of mobile viewport metrics from `window.visualViewport` + CSS env().
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MobileViewportMetrics {
    pub keyboard_inset: f32,
    pub safe_area: SafeAreaInsets,
    pub visual_width: f32,
    pub visual_height: f32,
    pub scale: f32,
}

/// Structured error returned when initializing the mobile viewport DOM probe fails.
#[derive(Debug, Error)]
pub enum ViewportProbeError {
    #[error("browser document unavailable for safe-area probe")]
    DocumentUnavailable,
    #[error("failed to create or attach safe-area probe element")]
    ElementCreationFailed,
}

/// Compute bottom software-keyboard occlusion from `window.innerHeight` and
/// `window.visualViewport.{height, offsetTop}`:
///
/// `keyboard_inset = max(0, innerHeight - vv.height - vv.offsetTop)`
pub fn compute_keyboard_inset(
    inner_height: f64,
    visual_height: f64,
    visual_offset_top: f64,
) -> f32 {
    if !inner_height.is_finite()
        || !visual_height.is_finite()
        || !visual_offset_top.is_finite()
        || inner_height <= 0.0
        || visual_height <= 0.0
    {
        return 0.0;
    }
    let raw = (inner_height - visual_height - visual_offset_top).max(0.0);
    if raw < KEYBOARD_INSET_EPSILON_PX {
        0.0
    } else {
        raw as f32
    }
}

/// Parse a `getComputedStyle` pixel length (e.g. `"34px"`, `"12.5px"`) into
/// non-negative logical CSS pixels.
pub fn parse_css_px(raw: &str) -> f32 {
    let trimmed = raw.trim();
    let numeric = trimmed.strip_suffix("px").unwrap_or(trimmed).trim();
    match numeric.parse::<f32>() {
        Ok(value) if value.is_finite() && value > 0.0 => value,
        _ => 0.0,
    }
}

/// Owns the hidden CSS `env(safe-area-inset-*)` probe element and reads live
/// `VisualViewport` metrics on resize/scroll.
pub(crate) struct MobileViewportObserver {
    window: Window,
    probe: HtmlElement,
    last: MobileViewportMetrics,
}

impl MobileViewportObserver {
    /// Create or reuse the hidden safe-area probe attached to `document.body`.
    pub(crate) fn create(window: &Window, document: &Document) -> Result<Self, ViewportProbeError> {
        let probe: HtmlElement = match document.get_element_by_id(SAFE_AREA_PROBE_ID) {
            Some(el) => el
                .dyn_into::<HtmlElement>()
                .map_err(|_| ViewportProbeError::ElementCreationFailed)?,
            None => {
                let el = document
                    .create_element("div")
                    .map_err(|_| ViewportProbeError::ElementCreationFailed)?;
                el.set_id(SAFE_AREA_PROBE_ID);
                let _ = el.set_attribute("aria-hidden", "true");
                let _ = el.set_attribute("style", SAFE_AREA_PROBE_STYLE);
                let html_el: HtmlElement = el
                    .dyn_into::<HtmlElement>()
                    .map_err(|_| ViewportProbeError::ElementCreationFailed)?;
                if let Some(body) = document.body() {
                    let _ = body.append_child(&html_el);
                } else if let Some(root) = document.document_element() {
                    let _ = root.append_child(&html_el);
                } else {
                    return Err(ViewportProbeError::DocumentUnavailable);
                }
                html_el
            }
        };

        let mut observer = Self {
            window: window.clone(),
            probe,
            last: MobileViewportMetrics::default(),
        };
        observer.last = observer.sample();
        Ok(observer)
    }

    /// Re-sample `VisualViewport` and safe-area insets. Returns `Some(metrics)`
    /// when any metric changed meaningfully since the previous sample.
    pub(crate) fn refresh(&mut self) -> Option<MobileViewportMetrics> {
        let next = self.sample();
        let changed = (next.keyboard_inset - self.last.keyboard_inset).abs() >= 0.5
            || (next.safe_area.top - self.last.safe_area.top).abs() >= 0.5
            || (next.safe_area.right - self.last.safe_area.right).abs() >= 0.5
            || (next.safe_area.bottom - self.last.safe_area.bottom).abs() >= 0.5
            || (next.safe_area.left - self.last.safe_area.left).abs() >= 0.5;
        if changed {
            self.last = next;
            Some(next)
        } else {
            None
        }
    }

    /// Last sampled metrics.
    pub(crate) fn metrics(&self) -> MobileViewportMetrics {
        self.last
    }

    fn sample(&self) -> MobileViewportMetrics {
        let inner_w = self
            .window
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let inner_h = self
            .window
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let (keyboard_inset, visual_width, visual_height, scale) =
            match self.window.visual_viewport() {
                Some(vv) => {
                    let vh = vv.height();
                    let vw = vv.width();
                    let offset_top = vv.offset_top();
                    let scale = vv.scale();
                    (
                        compute_keyboard_inset(inner_h, vh, offset_top),
                        if vw.is_finite() && vw > 0.0 {
                            vw as f32
                        } else {
                            inner_w.max(0.0) as f32
                        },
                        if vh.is_finite() && vh > 0.0 {
                            vh as f32
                        } else {
                            inner_h.max(0.0) as f32
                        },
                        if scale.is_finite() && scale > 0.0 {
                            scale as f32
                        } else {
                            1.0
                        },
                    )
                }
                None => (0.0, inner_w.max(0.0) as f32, inner_h.max(0.0) as f32, 1.0),
            };
        let safe_area = self.sample_safe_area();
        MobileViewportMetrics {
            keyboard_inset,
            safe_area,
            visual_width,
            visual_height,
            scale,
        }
    }

    fn sample_safe_area(&self) -> SafeAreaInsets {
        let Ok(Some(style)) = self.window.get_computed_style(&self.probe) else {
            return SafeAreaInsets::default();
        };
        let prop = |name: &str| {
            style
                .get_property_value(name)
                .ok()
                .map(|raw| parse_css_px(&raw))
                .unwrap_or(0.0)
        };
        SafeAreaInsets {
            top: prop("padding-top"),
            right: prop("padding-right"),
            bottom: prop("padding-bottom"),
            left: prop("padding-left"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_inset_tracks_visual_viewport_height_and_offset() {
        // Software keyboard covers 316 px at bottom.
        assert_eq!(compute_keyboard_inset(844.0, 528.0, 0.0), 316.0);
        // iOS Safari scrolls visualViewport by 40 px while keyboard is open.
        assert_eq!(compute_keyboard_inset(844.0, 528.0, 40.0), 276.0);
        // No keyboard -> 0.
        assert_eq!(compute_keyboard_inset(844.0, 844.0, 0.0), 0.0);
        // Sub-pixel rounding jitter (< 1 px) clamps cleanly to 0.
        assert_eq!(compute_keyboard_inset(844.0, 843.4, 0.0), 0.0);
        // Non-finite or zero heights never produce NaN or negative occlusion.
        assert_eq!(compute_keyboard_inset(f64::NAN, 500.0, 0.0), 0.0);
        assert_eq!(compute_keyboard_inset(800.0, 0.0, 0.0), 0.0);
        assert_eq!(compute_keyboard_inset(800.0, 900.0, 0.0), 0.0);
    }

    #[test]
    fn parse_css_px_handles_valid_and_invalid_values() {
        assert_eq!(parse_css_px("47px"), 47.0);
        assert_eq!(parse_css_px(" 34.5px "), 34.5);
        assert_eq!(parse_css_px("0px"), 0.0);
        assert_eq!(parse_css_px("-4px"), 0.0);
        assert_eq!(parse_css_px("auto"), 0.0);
        assert_eq!(parse_css_px(""), 0.0);
    }

    #[test]
    fn safe_area_probe_style_reads_all_four_css_env_insets() {
        for edge in ["top", "right", "bottom", "left"] {
            let token = format!("env(safe-area-inset-{edge}, 0px)");
            assert!(
                SAFE_AREA_PROBE_STYLE.contains(&token),
                "probe style missing {token}"
            );
        }
    }
}

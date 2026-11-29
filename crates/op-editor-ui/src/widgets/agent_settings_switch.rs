use crate::theme::Theme;
use crate::widgets::button::{kit_theme, paint_kit_surface};
use crate::widgets::PaintCx;
use crate::Rect;
use jian_kit::Switch;

pub(super) const SETTINGS_SWITCH_W: f32 = 36.0;
pub(super) const SETTINGS_SWITCH_H: f32 = 20.0;
const KNOB_INSET: f32 = 2.0;

/// Build a retained [`jian_kit::Switch`] themed for the settings modal
/// (`status_success` ON track, `input` OFF track).
#[allow(dead_code)]
pub(super) fn build_kit_settings_switch(
    id: &'static str,
    label: &str,
    enabled: bool,
    theme: &Theme,
) -> Switch {
    let mut switch_theme = kit_theme(theme);
    switch_theme.accent = theme.status_success;
    switch_theme.surface_elevated = theme.input;
    Switch::new(id, label, enabled).theme(switch_theme)
}

/// Paint the settings switch track through `jian-kit`'s `paint_element_into`
/// bridge (`36x20` pill: `status_success` ON / `input` OFF) and the 16 px
/// circular `primary_foreground` thumb with 2 px inset.
pub(super) fn paint_settings_switch(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    enabled: bool,
) {
    let track_color = if enabled {
        theme.status_success
    } else {
        theme.input
    };
    paint_kit_surface(
        cx.backend,
        theme,
        rect,
        rect.size.y / 2.0,
        Some(track_color),
        None,
    );
    let knob_size = (rect.size.y - KNOB_INSET * 2.0).max(0.0);
    let knob_x = if enabled {
        rect.origin.x + rect.size.x - KNOB_INSET - knob_size
    } else {
        rect.origin.x + KNOB_INSET
    };
    let knob = Rect::xywh(knob_x, rect.origin.y + KNOB_INSET, knob_size, knob_size);
    cx.backend.fill_oval(knob, theme.primary_foreground);
}

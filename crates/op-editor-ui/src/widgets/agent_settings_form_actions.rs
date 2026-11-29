//! Shared Save / Cancel row and `jian-kit` paint helpers for settings forms.

use crate::theme::Theme;
use crate::widgets::agent_settings_i18n::t as t_settings;
use crate::widgets::button::paint_ghost_button_feedback;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::text_metrics;
use crate::widgets::PaintCx;
use crate::{Color, Density, Point2D, Rect, TextLayout};
use jian_kit::paint_bridge::paint_element_into;
use jian_kit::ButtonVariant;
use jian_ui::accesskit::Role;
use jian_ui::prelude::*;
use op_editor_core::editor_ui_state::EditorUiState;

const FORM_BTN_W: f32 = 68.0;
const FORM_BTN_H: f32 = 26.0;
const TOUCH_FORM_BTN_W: f32 = 92.0;
const TOUCH_FORM_BTN_H: f32 = 44.0;

/// Paint a themed rounded card/panel/pill surface via `jian-kit`'s embedded paint bridge.
pub(crate) fn paint_settings_kit_box(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    radius: f32,
    fill: Option<Color>,
    border: Option<Color>,
) {
    if rect.size.x <= 0.0 || rect.size.y <= 0.0 {
        return;
    }
    let kit_theme = theme.to_jian_kit_theme(Density::Default, false);
    let mut el = div().w(rect.size.x).h(rect.size.y).rounded(radius);
    if let Some(bg) = fill {
        el = el.bg(bg);
    }
    if let Some(stroke) = border {
        el = el.border_1().border_color(stroke);
    }
    let _ = paint_element_into(cx.backend, rect, &kit_theme, el);
}

/// Paint a themed `jian-kit` button chrome + optional centered label into `rect`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_settings_kit_button(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    label: &str,
    variant: ButtonVariant,
    enabled: bool,
    hovered: bool,
    pressed: bool,
    font_size: f32,
    destructive_outline: bool,
) {
    if rect.size.x <= 0.0 || rect.size.y <= 0.0 {
        return;
    }
    let kit_theme = theme.to_jian_kit_theme(Density::Default, false);
    let (fill, border, fg) = if destructive_outline {
        (
            if hovered {
                Some(theme.destructive.with_alpha(0.08))
            } else {
                None
            },
            Some(theme.destructive),
            theme.destructive,
        )
    } else {
        match (variant, enabled) {
            (ButtonVariant::Primary, true) => (Some(theme.primary), None, theme.primary_foreground),
            (ButtonVariant::Primary, false) => (
                Some(theme.muted),
                Some(theme.border),
                theme.muted_foreground,
            ),
            (ButtonVariant::Outline, _) => (
                if hovered && enabled {
                    Some(theme.button_hover)
                } else {
                    None
                },
                Some(theme.border),
                if enabled {
                    theme.foreground
                } else {
                    theme.muted_foreground
                },
            ),
            (ButtonVariant::Destructive, _) => {
                (Some(theme.destructive), None, theme.destructive_foreground)
            }
            _ => (
                Some(theme.muted),
                Some(theme.border),
                if enabled {
                    theme.foreground
                } else {
                    theme.muted_foreground
                },
            ),
        }
    };
    let mut el = div()
        .w(rect.size.x)
        .h(rect.size.y)
        .rounded(6.0)
        .a11y_role(Role::Button)
        .a11y_disabled(!enabled);
    if !label.is_empty() {
        el = el.a11y_label(label.to_owned());
    }
    if let Some(bg) = fill {
        el = el.bg(bg);
    }
    if let Some(stroke) = border {
        el = el.border_1().border_color(stroke);
    }
    let _ = paint_element_into(cx.backend, rect, &kit_theme, el);
    if enabled && pressed {
        paint_ghost_button_feedback(cx.backend, theme, rect, false, true);
    }
    if !label.is_empty() {
        let tw = text_metrics::measure_chrome(cx.backend, label, font_size);
        draw_text(
            cx,
            label,
            font_size,
            fg,
            rect.origin.x + (rect.size.x - tw) / 2.0,
            jian_widgets::centered_text_baseline_y(rect, font_size),
        );
    }
}

/// Paint a `jian-kit` Combobox/Select trigger surface + label + chevron into `rect`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_settings_kit_select_trigger(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    label: &str,
    hovered: bool,
    pressed: bool,
    font_size: f32,
) {
    let bg = if hovered {
        theme.button_hover
    } else {
        theme.background
    };
    paint_settings_kit_box(cx, theme, rect, 6.0, Some(bg), Some(theme.border));
    if pressed {
        paint_ghost_button_feedback(cx.backend, theme, rect, false, true);
    }
    let pad_x = 10.0;
    let chevron = 12.0;
    let avail = (rect.size.x - pad_x - chevron - 12.0).max(0.0);
    let fitted = text_metrics::fit_chrome(cx.backend, label, avail, font_size);
    draw_text(
        cx,
        &fitted,
        font_size,
        theme.foreground,
        rect.origin.x + pad_x,
        jian_widgets::centered_text_baseline_y(rect, font_size),
    );
    draw_icon(
        cx.backend,
        Icon::ChevronDown,
        Point2D::new(
            rect.origin.x + rect.size.x - chevron - 8.0,
            rect.origin.y + (rect.size.y - chevron) / 2.0,
        ),
        chevron,
        theme.muted_foreground,
        1.5,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn paint_form_actions(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    ui: &EditorUiState,
    card: Rect,
    form_h: f32,
    can_save: bool,
    cancel_pressed: bool,
    save_pressed: bool,
) {
    paint_form_actions_for_ui(
        cx,
        theme,
        ui,
        card,
        form_h,
        can_save,
        cancel_pressed,
        save_pressed,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn paint_form_actions_for_ui(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    ui: &EditorUiState,
    card: Rect,
    form_h: f32,
    can_save: bool,
    cancel_pressed: bool,
    save_pressed: bool,
    touch: bool,
) {
    paint_text_button(
        cx,
        theme,
        cancel_button_rect_for_ui(card, form_h, touch),
        t_settings(ui, "common.cancel"),
        ButtonVariant::Outline,
        true,
        cancel_pressed,
        touch,
    );
    paint_text_button(
        cx,
        theme,
        save_button_rect_for_ui(card, form_h, touch),
        t_settings(ui, "common.save"),
        ButtonVariant::Primary,
        can_save,
        save_pressed,
        touch,
    );
}

pub fn save_button_rect(card: Rect, form_h: f32) -> Rect {
    save_button_rect_for_ui(card, form_h, false)
}

pub fn save_button_rect_for_ui(card: Rect, form_h: f32, touch: bool) -> Rect {
    let (width, height, bottom_pad) = if touch {
        (TOUCH_FORM_BTN_W, TOUCH_FORM_BTN_H, 8.0)
    } else {
        (FORM_BTN_W, FORM_BTN_H, 5.0)
    };
    Rect {
        origin: Point2D::new(
            card.origin.x + card.size.x - if touch { 16.0 } else { 12.0 } - width,
            card.origin.y + form_h + bottom_pad,
        ),
        size: Point2D::new(width, height),
    }
}

pub fn cancel_button_rect(card: Rect, form_h: f32) -> Rect {
    cancel_button_rect_for_ui(card, form_h, false)
}

pub fn cancel_button_rect_for_ui(card: Rect, form_h: f32, touch: bool) -> Rect {
    let width = if touch { TOUCH_FORM_BTN_W } else { FORM_BTN_W };
    Rect {
        origin: Point2D::new(
            save_button_rect_for_ui(card, form_h, touch).origin.x
                - if touch { 12.0 } else { 8.0 }
                - width,
            save_button_rect_for_ui(card, form_h, touch).origin.y,
        ),
        size: Point2D::new(width, if touch { TOUCH_FORM_BTN_H } else { FORM_BTN_H }),
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_text_button(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    label: &str,
    variant: ButtonVariant,
    enabled: bool,
    pressed: bool,
    touch: bool,
) {
    let is_primary = matches!(variant, ButtonVariant::Primary);
    let effective_variant = if is_primary && !enabled {
        ButtonVariant::Outline
    } else {
        variant
    };
    let font_size = if touch { 15.0 } else { 11.0 };
    paint_settings_kit_button(
        cx,
        theme,
        rect,
        "",
        effective_variant,
        enabled,
        !is_primary,
        pressed,
        font_size,
        false,
    );
    let fg = match (is_primary, enabled) {
        (true, true) => theme.primary_foreground,
        (_, true) => theme.foreground,
        _ => theme.muted_foreground,
    };
    let tw = text_metrics::measure_chrome(cx.backend, label, font_size);
    draw_text(
        cx,
        label,
        font_size,
        fg,
        rect.origin.x + (rect.size.x - tw) / 2.0,
        if touch {
            jian_widgets::centered_text_baseline_y(rect, font_size)
        } else {
            rect.origin.y + 17.0
        },
    );
}

fn draw_text(cx: &mut PaintCx<'_>, text: &str, size: f32, color: Color, x: f32, y: f32) {
    let layout = TextLayout::single_run(
        text,
        "system-ui",
        size,
        (color).to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(&layout, Point2D::new(x, y));
}

//! Shared button chrome and `jian-kit` paint-bridge helpers for `op-editor-ui`.

use crate::{Color, Density, Rect, RenderBackend, Theme};
use jian_kit::paint_element_into;
use jian_ui::prelude::*;
use jian_widgets::{Density as LegacyDensity, Tokens};

/// Bridge an OpenPencil [`Theme`] to a default-density [`jian_kit::Theme`].
pub(crate) fn kit_theme(theme: &Theme) -> jian_kit::Theme {
    theme.to_jian_kit_theme(Density::Default, false)
}

/// Paint a styled rounded surface through `jian-kit`'s 3-phase `paint_element_into`
/// bridge without disturbing the caller's active `RenderBackend` frame.
pub(crate) fn paint_kit_surface(
    backend: &mut dyn RenderBackend,
    theme: &Theme,
    rect: Rect,
    radius: f32,
    fill: Option<Color>,
    border: Option<(Color, f32)>,
) {
    let mut surface = div().size_full().rounded(radius);
    if let Some(bg) = fill {
        surface = surface.bg(bg);
    }
    if let Some((color, width)) = border {
        surface = surface.border_width(width).border_color(color);
    }
    let _ = paint_element_into(backend, rect, &kit_theme(theme), surface);
}

pub(crate) fn tokens_from_theme(theme: &Theme) -> Tokens {
    Tokens {
        background: theme.background,
        foreground: theme.foreground,
        card: theme.card,
        card_foreground: theme.card_foreground,
        popover: theme.popover,
        popover_foreground: theme.popover_foreground,
        primary: theme.primary,
        primary_foreground: theme.primary_foreground,
        muted: theme.muted,
        muted_foreground: theme.muted_foreground,
        border: theme.border,
        accent: theme.accent,
        accent_foreground: theme.accent_foreground,
        destructive: theme.destructive,
        destructive_foreground: theme.destructive_foreground,
        secondary: theme.secondary,
        secondary_foreground: theme.secondary_foreground,
        input: theme.input,
        ring: theme.ring,
        button_hover: theme.button_hover,
        row_selected: theme.row_selected,
        row_selected_primary: theme.row_selected_primary,
        radius: 6.0,
        density: LegacyDensity::Desktop,
    }
}

pub(crate) fn paint_ghost_button_feedback(
    backend: &mut dyn RenderBackend,
    theme: &Theme,
    rect: Rect,
    hovered: bool,
    pressed: bool,
) -> Color {
    paint_button_feedback_wash(backend, theme, rect, 6.0, hovered, pressed)
}

pub(crate) fn paint_button_feedback_wash(
    backend: &mut dyn RenderBackend,
    theme: &Theme,
    rect: Rect,
    radius: f32,
    hovered: bool,
    pressed: bool,
) -> Color {
    if hovered || pressed {
        let color = if pressed {
            theme.button_hover.with_alpha(theme.button_hover.a * 1.8)
        } else {
            theme.button_hover
        };
        paint_kit_surface(backend, theme, rect, radius, Some(color), None);
        theme.foreground
    } else {
        theme.muted_foreground
    }
}

/// Build a retained `jian-kit` [`jian_kit::Button`] themed from an OpenPencil [`Theme`].
#[allow(dead_code)]
pub(crate) fn build_kit_button(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    variant: jian_kit::ButtonVariant,
    theme: &Theme,
) -> jian_kit::Button {
    jian_kit::Button::new(id, label)
        .variant(variant)
        .theme(kit_theme(theme))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_capture_backend::CaptureBackend;

    #[test]
    fn ghost_feedback_paints_pressed_token() {
        let theme = Theme::dark();
        let mut backend = CaptureBackend::default();
        let rect = Rect::xywh(8.0, 10.0, 32.0, 32.0);

        let icon_color = paint_ghost_button_feedback(&mut backend, &theme, rect, true, true);

        assert_eq!(
            backend.round_fills,
            vec![(
                rect,
                6.0,
                theme.button_hover.with_alpha(theme.button_hover.a * 1.8)
            )]
        );
        assert_eq!(icon_color, theme.foreground);
    }

    #[test]
    fn ghost_feedback_hover_only_paints_hover_token() {
        let theme = Theme::dark();
        let mut backend = CaptureBackend::default();
        let rect = Rect::xywh(8.0, 10.0, 32.0, 32.0);

        let icon_color = paint_ghost_button_feedback(&mut backend, &theme, rect, true, false);

        assert_eq!(backend.round_fills, vec![(rect, 6.0, theme.button_hover)]);
        assert_eq!(icon_color, theme.foreground);
    }

    #[test]
    fn ghost_feedback_idle_paints_no_background() {
        let theme = Theme::dark();
        let mut backend = CaptureBackend::default();
        let rect = Rect::xywh(8.0, 10.0, 32.0, 32.0);

        let icon_color = paint_ghost_button_feedback(&mut backend, &theme, rect, false, false);

        assert!(backend.round_fills.is_empty());
        assert_eq!(icon_color, theme.muted_foreground);
    }
}

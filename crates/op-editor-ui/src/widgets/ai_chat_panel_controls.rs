//! The staged-attachment row for [`super::ai_chat_panel::
//! AIChatPlaceholder`] — one chip per staged file, present only when
//! `pending_attachments` is non-empty, so every staged attachment is
//! visible and removable.
//!
//! Paint + hit-test share the layout helpers so a click always lands
//! on the chip the user sees — no text measurement in the hot path.
//!
//! This module also carried a **controls row** (a thinking-mode chip, an
//! effort chip, an attach button) until 2026-08. No paint path had called
//! it since the footer was redesigned into a single toolbar row, so the
//! chips were unreachable chrome that still looked wired. The thinking
//! control now lives in the footer proper — see
//! `ai_chat_thinking_toggle` — and the effort chip has no UI at all
//! (`ChatState::effort_level` is still honoured by the providers and
//! still cyclable through `AIChatHit::CycleEffort`).

use super::ai_chat_hit::AIChatHit;
use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::PaintCx;
use crate::{Color, Density, Point2D, Rect, TextLayout};
use jian_kit::paint_bridge::paint_element_into;
use jian_kit::Separator;
use jian_ui::prelude::*;
use op_editor_core::chat::ChatState;

/// Height of the staged-attachment strip — shown only when at least
/// one attachment is staged.
pub const ATTACHMENT_ROW_HEIGHT: f32 = 28.0;

const CHIP_H: f32 = 22.0;
const GAP: f32 = 6.0;
/// Attachment-chip width — sized so the per-turn cap of four chips
/// fits the ~348 px input strip (`4 * 80 + 3 * GAP = 338`).
const ATTACH_CHIP_W: f32 = 80.0;

/// Rects for each staged-attachment chip within the attachment row.
/// A chip that would overflow the row is not laid out — but the row
/// is sized so the per-turn cap of four always fits.
pub(crate) fn attachment_chip_rects(row_rect: Rect, count: usize) -> Vec<Rect> {
    let y = row_rect.origin.y + (ATTACHMENT_ROW_HEIGHT - CHIP_H) / 2.0;
    let right_edge = row_rect.origin.x + row_rect.size.x;
    let mut rects = Vec::with_capacity(count);
    let mut x = row_rect.origin.x;
    for _ in 0..count {
        if x + ATTACH_CHIP_W > right_edge {
            break;
        }
        rects.push(Rect {
            origin: Point2D::new(x, y),
            size: Point2D::new(ATTACH_CHIP_W, CHIP_H),
        });
        x += ATTACH_CHIP_W + GAP;
    }
    rects
}

/// Resolve a click inside the attachment strip — a chip click removes
/// that attachment.
pub fn attachment_row_hit(
    row_rect: Rect,
    point: Point2D,
    attachment_count: usize,
) -> Option<AIChatHit> {
    for (i, chip) in attachment_chip_rects(row_rect, attachment_count)
        .iter()
        .enumerate()
    {
        if (*chip).contains(point) {
            return Some(AIChatHit::RemoveAttachment(i));
        }
    }
    None
}

/// Shorten an attachment file name so it fits the fixed chip width.
fn truncate_name(name: &str) -> String {
    let mut chars: Vec<char> = name.chars().collect();
    if chars.len() > 8 {
        chars.truncate(7);
        let mut s: String = chars.into_iter().collect();
        s.push('…');
        s
    } else {
        chars.into_iter().collect()
    }
}

/// Paint a themed rounded surface box via `jian-kit`'s embedded paint bridge.
pub(crate) fn paint_kit_surface(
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

/// Paint a horizontal `jian_kit::Separator` divider into `rect`.
pub(crate) fn paint_kit_separator(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect, color: Color) {
    if rect.size.x <= 0.0 {
        return;
    }
    let mut kit_theme = theme.to_jian_kit_theme(Density::Default, false);
    kit_theme.border = color;
    let sep = Separator::horizontal("ai-chat-separator")
        .length(rect.size.x)
        .theme(kit_theme);
    let _ = paint_element_into(cx.backend, rect, &kit_theme, sep);
}

/// Paint the staged-attachment strip — one chip (name + trailing ✕)
/// per pending attachment.
pub fn paint_attachment_row(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    row_rect: Rect,
    state: &ChatState,
) {
    let rects = attachment_chip_rects(row_rect, state.pending_attachments.len());
    for (chip, att) in rects.iter().zip(state.pending_attachments.iter()) {
        paint_kit_surface(cx, theme, *chip, 6.0, Some(theme.muted), Some(theme.border));
        let cy = chip.origin.y + chip.size.y / 2.0;
        let name = TextLayout::single_run(
            &truncate_name(&att.name),
            "system-ui",
            11.0,
            (theme.foreground).to_jian(),
            Point2D::new(0.0, 0.0),
        );
        cx.backend
            .draw_text(&name, Point2D::new(chip.origin.x + 8.0, cy + 4.0));
        draw_icon(
            cx.backend,
            Icon::Close,
            Point2D::new(chip.origin.x + chip.size.x - 16.0, cy - 6.0),
            12.0,
            theme.muted_foreground,
            1.4,
        );
    }
}

/// Draw a single text label — shared by the AI-chat panel paint paths.
pub(crate) fn draw_label(
    cx: &mut PaintCx<'_>,
    text: &str,
    size: f32,
    color: Color,
    x: f32,
    y: f32,
) {
    let label = TextLayout::single_run(
        text,
        "system-ui",
        size,
        (color).to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(&label, Point2D::new(x, y));
}

/// Neutral hover wash color for the chat panel's borderless controls.
/// Used in paint tests to verify hover tint values.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn chat_neutral_hover_color(theme: &Theme) -> Color {
    chat_neutral_feedback_color(theme, false)
}

/// Neutral hover/press wash color (a faint foreground tint).
pub(crate) fn chat_neutral_feedback_color(theme: &Theme, pressed: bool) -> Color {
    Color {
        r: theme.foreground.r,
        g: theme.foreground.g,
        b: theme.foreground.b,
        a: if pressed { 0.18 } else { 0.12 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(height: f32) -> Rect {
        Rect {
            origin: Point2D::new(20.0, 100.0),
            size: Point2D::new(348.0, height),
        }
    }

    #[test]
    fn all_four_attachment_chips_fit_the_strip() {
        // The per-turn cap is four; every chip must lie within the
        // ~348 px strip so none is hidden / un-removable.
        let r = strip(ATTACHMENT_ROW_HEIGHT);
        let rects = attachment_chip_rects(r, 4);
        assert_eq!(rects.len(), 4);
        for chip in &rects {
            assert!(chip.origin.x + chip.size.x <= r.origin.x + r.size.x);
        }
    }

    #[test]
    fn attachment_row_hit_resolves_chip_index() {
        let r = strip(ATTACHMENT_ROW_HEIGHT);
        let rects = attachment_chip_rects(r, 4);
        // Click the third chip.
        let third = rects[2];
        let p = Point2D::new(third.origin.x + 10.0, third.origin.y + third.size.y / 2.0);
        assert_eq!(
            attachment_row_hit(r, p, 4),
            Some(AIChatHit::RemoveAttachment(2))
        );
    }

    #[test]
    fn truncate_name_keeps_short_names() {
        assert_eq!(truncate_name("a.png"), "a.png");
        assert_eq!(truncate_name("screenshot.png").chars().count(), 8);
    }
}

//! The Studio surfaces' keyboard focus ring, rendered through `jian-kit`'s
//! `paint_element_into` bridge.
//!
//! Home and the generation workspace are custom-painted, so they have no
//! platform focus indicator; this is theirs. It is a focus-VISIBLE ring:
//! the hosts only set a keyboard focus from Tab / Shift+Tab and drop it on
//! any pointer press, so the ring never shows for mouse users.

use crate::theme::FocusRingTokens;
use crate::{Color, Rect, RenderBackend};
use jian_kit::{paint_element_into, Theme as KitTheme};
use jian_ui::prelude::*;

/// Gap between the focused target's edge and the ring.
pub const FOCUS_RING_OFFSET: f32 = 2.0;
/// Ring stroke width.
pub const FOCUS_RING_WIDTH: f32 = 2.0;

/// Stroke the focus ring `FOCUS_RING_OFFSET` px outside `rect`, with the
/// target's own `radius` grown by the same offset so the ring stays
/// concentric with rounded targets.
pub fn paint_focus_ring(backend: &mut dyn RenderBackend, rect: Rect, radius: f32, color: Color) {
    let ring = Rect::xywh(
        rect.origin.x - FOCUS_RING_OFFSET,
        rect.origin.y - FOCUS_RING_OFFSET,
        rect.size.x + FOCUS_RING_OFFSET * 2.0,
        rect.size.y + FOCUS_RING_OFFSET * 2.0,
    );
    let theme = KitTheme::default();
    let el = div()
        .size_full()
        .rounded(radius + FOCUS_RING_OFFSET)
        .border_width(FOCUS_RING_WIDTH)
        .border_color(color);
    let _ = paint_element_into(backend, ring, &theme, el);
}

/// Stroke a focus-visible ring using resolved [`FocusRingTokens`] (including
/// the contrasting outer halo when `prefers_high_contrast` is active, spec §4.7).
pub fn paint_focus_ring_tokens(
    backend: &mut dyn RenderBackend,
    rect: Rect,
    radius: f32,
    tokens: FocusRingTokens,
) {
    let offset = tokens.offset_px.max(0.0);
    let ring = Rect::xywh(
        rect.origin.x - offset,
        rect.origin.y - offset,
        rect.size.x + offset * 2.0,
        rect.size.y + offset * 2.0,
    );
    let theme = KitTheme {
        focus_ring: tokens.color,
        focus_ring_width: tokens.width_px,
        ..KitTheme::default()
    };

    if tokens.outer_halo.a > 0.0 {
        let halo_offset = offset + tokens.width_px;
        let halo = Rect::xywh(
            rect.origin.x - halo_offset,
            rect.origin.y - halo_offset,
            rect.size.x + halo_offset * 2.0,
            rect.size.y + halo_offset * 2.0,
        );
        let halo_el = div()
            .size_full()
            .rounded(radius + halo_offset)
            .border_width(1.5)
            .border_color(tokens.outer_halo);
        let _ = paint_element_into(backend, halo, &theme, halo_el);
    }
    let ring_el = div()
        .size_full()
        .rounded(radius + offset)
        .border_width(tokens.width_px)
        .border_color(tokens.color);
    let _ = paint_element_into(backend, ring, &theme, ring_el);
}

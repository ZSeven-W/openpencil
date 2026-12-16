use super::*;

const SCROLLBAR_HEIGHT: f32 = 16.0;
const MIN_THUMB: f32 = 32.0;

pub(in crate::widgets) struct Columns {
    pub(super) viewport: Rect,
    pub(super) width: f32,
    pub(in crate::widgets) max: f32,
    pub(in crate::widgets) offset: f32,
}

impl VariablesPanel {
    pub(in crate::widgets) fn columns(&self, rect: Rect) -> Columns {
        let count = self.variant_column_count();
        let width = variant_column_width(rect, count);
        let available = columns_width(rect);
        let max = (MIN_COLUMN_WIDTH * count as f32 - available).max(0.0);
        Columns {
            viewport: Rect {
                origin: Point2D::new(value_column_x(rect), rect.origin.y + HEADER_HEIGHT),
                size: Point2D::new(available, rect.size.y - HEADER_HEIGHT - FOOTER_HEIGHT),
            },
            width,
            max,
            offset: self.scroll_x.clamp(0.0, max),
        }
    }

    pub(super) fn scrollbar_height(&self, rect: Rect) -> f32 {
        if self.columns(rect).max > 0.0 {
            SCROLLBAR_HEIGHT
        } else {
            0.0
        }
    }
}

impl Columns {
    pub(super) fn origin(&self) -> f32 {
        self.viewport.origin.x - self.offset
    }

    pub(super) fn visible(&self, index: usize) -> bool {
        let left = self.width * index as f32 - self.offset;
        left + self.width > 0.0 && left < self.viewport.size.x
    }

    pub(super) fn track(&self) -> Rect {
        Rect {
            origin: Point2D::new(
                self.viewport.origin.x,
                self.viewport.origin.y + self.viewport.size.y - SCROLLBAR_HEIGHT,
            ),
            size: Point2D::new(self.viewport.size.x, SCROLLBAR_HEIGHT),
        }
    }

    pub(super) fn thumb(&self) -> Rect {
        let mut thumb = self.track();
        let available = thumb.size.x;
        thumb.size.x = (available * available / (available + self.max))
            .max(MIN_THUMB)
            .min(available);
        thumb.origin.x += (available - thumb.size.x) * (self.offset / self.max);
        thumb
    }

    pub(in crate::widgets) fn start_drag(&self, state: &mut EditorState, cursor: f32) {
        let thumb = self.thumb();
        let distance = cursor - thumb.origin.x;
        let grab = if (0.0..=thumb.size.x).contains(&distance) {
            distance
        } else {
            thumb.size.x / 2.0
        };
        state.editor_ui.variables_column_drag = Some(grab);
        self.drag(state, cursor, grab);
    }

    pub(in crate::widgets) fn drag(&self, state: &mut EditorState, cursor: f32, grab: f32) {
        if self.max <= 0.0 {
            return;
        }
        let travel = self.viewport.size.x - self.thumb().size.x;
        let fraction = (cursor - self.viewport.origin.x - grab) / travel.max(1.0);
        state.editor_ui.variables_scroll_x = fraction.clamp(0.0, 1.0) * self.max;
    }

    pub(super) fn paint_scrollbar(&self, cx: &mut PaintCx<'_>, theme: &Theme) {
        if self.max <= 0.0 {
            return;
        }
        for (mut bar, color) in [
            (self.track(), theme.muted),
            (self.thumb(), theme.muted_foreground),
        ] {
            bar.origin.y += 4.0;
            bar.size.y -= 8.0;
            cx.backend.fill_round_rect(bar, 4.0, color);
        }
    }
}

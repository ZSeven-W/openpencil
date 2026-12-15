use crate::theme::Theme;
use crate::widgets::property_panel_inputs::paint_surface_pill;
use crate::widgets::text_metrics;
use crate::widgets::{draw_icon, Icon, PaintCx};
use crate::{Point2D, Rect};

pub(super) fn paint_axis_picker(panel: &super::VariablesPanel, cx: &mut PaintCx<'_>, rect: Rect) {
    let Some((index, chip)) = panel.active_chip() else {
        return;
    };
    let bounds = panel.chip_rect(rect);
    let theme = panel.theme;
    let button = super::VariablesPanelButton::AxisChip(index);
    let fill = if panel.hover == Some(button)
        || panel.pressed == Some(button)
        || panel.dropdown_open.is_some()
    {
        theme.button_hover
    } else {
        theme.muted
    };
    paint_surface_pill(cx, &theme, bounds, 6.0, fill);
    let label = crate::util::ellipsize_to_width(&chip.value, bounds.size.x - 34.0, |text| {
        text_metrics::measure_chrome(cx.backend, text, 13.0)
    });
    super::paint::paint_text(
        cx,
        &label,
        13.0,
        theme.foreground,
        bounds.origin.x + 8.0,
        bounds.origin.y + 18.0,
    );
    draw_icon(
        cx.backend,
        Icon::ChevronDown,
        Point2D::new(
            bounds.origin.x + bounds.size.x - 19.0,
            bounds.origin.y + 7.0,
        ),
        12.0,
        theme.foreground,
        1.5,
    );
}

pub(super) fn control_center_y(rect: Rect) -> f32 {
    rect.origin.y + super::HEADER_HEIGHT / 2.0
}

pub(super) fn icon_origin(rect: Rect, x_offset: f32, size: f32) -> Point2D {
    Point2D::new(
        rect.origin.x + x_offset,
        control_center_y(rect) - size / 2.0,
    )
}

pub(super) fn text_baseline(rect: Rect, font_size: f32) -> f32 {
    control_center_y(rect) + font_size * 0.36
}

/// Paint theme-axis tab labels and hover pills via `jian-kit`.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_theme_tabs(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    labels: &[&str],
    tab_rects: &[Rect],
    active_idx: usize,
    hover: Option<usize>,
) {
    for (idx, (label, tab_rect)) in labels.iter().zip(tab_rects.iter()).enumerate() {
        let is_active = idx == active_idx;
        if hover == Some(idx) {
            paint_surface_pill(cx, theme, *tab_rect, 4.0, theme.button_hover);
        }
        let color = if is_active {
            theme.foreground
        } else {
            theme.muted_foreground
        };
        let label_x = tab_rect.origin.x + 4.0;
        super::paint::paint_text(cx, label, 13.0, color, label_x, text_baseline(rect, 13.0));
        if is_active {
            let chevron_x = label_x + text_metrics::measure_chrome(cx.backend, label, 13.0) + 6.0;
            draw_icon(
                cx.backend,
                Icon::ChevronDown,
                icon_origin(rect, chevron_x - rect.origin.x, 11.0),
                11.0,
                color,
                1.5,
            );
        }
    }
}

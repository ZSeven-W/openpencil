//! Paint of the motion timeline panel, from the shared layout walk.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::motion_timeline::{MotionTimelineView, TimelineLane, TimelineRow};
use crate::widgets::motion_timeline_layout::{RowLayout, TimelineLayout, KEYFRAME_R, ROW_H};
use crate::widgets::{text_metrics, PaintCx};
use crate::{Color, Density, Point2D, Rect, TextLayout};
use jian_kit::paint_bridge::{paint_element_into, paint_element_with_app};
use jian_kit::prelude::{
    Badge, BadgeVariant, Button, ButtonSize, Keyframe, Separator, TimelineState, TimelineTrack,
    TimelineView,
};

/// Tick spacings the ruler picks from: the first at least this many
/// pixels apart.
const TICK_STEPS_MS: [f64; 8] = [50.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 5000.0];
const MIN_TICK_PX: f32 = 56.0;

pub fn paint_motion_timeline(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    view: &MotionTimelineView,
) {
    let layout = TimelineLayout::new(rect, view);
    let kit_theme = theme.to_jian_kit_theme(Density::Compact, false);
    cx.backend.save();
    cx.backend.clip_rect(rect);
    cx.backend.fill_rect(rect, theme.background);
    paint_kit_timeline_backdrop(cx, &kit_theme, &layout, view);
    cx.backend.fill_rect(layout.labels, theme.card);
    let _ = paint_element_into(
        cx.backend,
        Rect::xywh(rect.origin.x, rect.origin.y, rect.size.x, 1.0),
        &kit_theme,
        Separator::horizontal("motion-timeline-top-sep")
            .length(rect.size.x.max(1.0))
            .theme(kit_theme),
    );
    let header_bottom = layout.header.origin.y + layout.header.size.y;
    let _ = paint_element_into(
        cx.backend,
        Rect::xywh(rect.origin.x, header_bottom, rect.size.x, 1.0),
        &kit_theme,
        Separator::horizontal("motion-timeline-header-sep")
            .length(rect.size.x.max(1.0))
            .theme(kit_theme),
    );
    paint_header(cx, theme, &kit_theme, &layout, view);
    paint_ruler(cx, theme, &layout, view);
    paint_lanes(cx, theme, &layout, view);
    paint_playhead(cx, theme, &layout, view);
    paint_scroll_indicators(cx, theme, &layout);
    cx.backend.restore();
    // The screen dropdown rises over the canvas, outside the panel's clip.
    paint_scope_menu(cx, theme, &layout, view);
}

/// Renders the underlying `jian_kit::TimelineView` frame surface synced to the
/// active clip duration, playhead, and keyframe tracks before OpenPencil paints
/// its detailed lane strips and interactive diamond markers on top.
fn paint_kit_timeline_backdrop(
    cx: &mut PaintCx<'_>,
    kit_theme: &jian_kit::Theme,
    layout: &TimelineLayout,
    view: &MotionTimelineView,
) {
    let body = Rect::xywh(
        layout.rect.origin.x,
        layout.ruler.origin.y,
        layout.rect.size.x,
        (layout.rect.origin.y + layout.rect.size.y - layout.ruler.origin.y).max(1.0),
    );
    if body.size.x <= 1.0 || body.size.y <= 1.0 {
        return;
    }
    let tracks: Vec<TimelineTrack> = view
        .rows
        .iter()
        .enumerate()
        .filter_map(|(idx, row)| {
            let strip = row.strip()?;
            let kfs = strip
                .keyframe_ms
                .iter()
                .map(|&ms| Keyframe::new(ms, 1.0))
                .collect();
            Some(TimelineTrack::new(format!("track-{idx}"), &row.label, kfs))
        })
        .collect();
    let mut state = TimelineState::new(view.clip_ms.max(1.0), tracks);
    state.set_playhead_ms(view.playhead_ms);
    state.px_per_sec = f64::from(view.zoom) * 1000.0;
    state.pan_ms = f64::from(layout.scroll_x / view.zoom.max(0.001));
    let mut app = jian_ui::App::new();
    let entity = app.new_entity(|_| state);
    let _ = paint_element_with_app(
        cx.backend,
        body,
        kit_theme,
        &mut app,
        TimelineView::new("motion-timeline-kit-view", entity)
            .height(body.size.y)
            .theme(*kit_theme),
    );
}

fn paint_scope_menu(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &TimelineLayout,
    view: &MotionTimelineView,
) {
    let (Some((frame, rows)), Some(screens)) = (&layout.scope_menu, &view.scope_menu) else {
        return;
    };
    cx.backend.fill_round_rect(*frame, 8.0, theme.popover);
    cx.backend.stroke_round_rect(*frame, 8.0, theme.border, 1.0);
    for ((id, rect), screen) in rows.iter().zip(screens) {
        let current = view.scope_id.as_deref() == Some(id.as_str());
        if current {
            cx.backend.fill_round_rect(*rect, 6.0, theme.muted);
        }
        let color = if screen.animates {
            theme.foreground
        } else {
            theme.muted_foreground
        };
        if current {
            icon_at(cx, Icon::Check, rect.origin.x + 6.0, *rect, color);
        }
        text(cx, &screen.label, rect.origin.x + 26.0, *rect, 12.0, color);
    }
}

fn paint_header(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    kit_theme: &jian_kit::Theme,
    layout: &TimelineLayout,
    view: &MotionTimelineView,
) {
    for (id, rect, key) in [
        ("timeline-audio-import", layout.audio_import, "audio.import"),
        ("timeline-voiceover", layout.voiceover, "audio.generate"),
        (
            "timeline-neural-voiceover",
            layout.neural_voiceover,
            "audio.neural",
        ),
    ] {
        if let Some(rect) = rect {
            let _ = paint_element_into(
                cx.backend,
                rect,
                kit_theme,
                Button::new(id, op_i18n::translate(view.locale, key))
                    .secondary()
                    .size(ButtonSize::Sm)
                    .theme(*kit_theme),
            );
        }
    }
    if view.audio_busy {
        let rect = Rect::xywh(
            layout.rect.origin.x + 436.0,
            layout.rect.origin.y + 33.0,
            300.0,
            23.0,
        );
        let _ = paint_element_into(
            cx.backend,
            rect,
            kit_theme,
            Badge::new(
                "timeline-audio-busy",
                op_i18n::translate(view.locale, "audio.busy"),
            )
            .variant(BadgeVariant::Outline)
            .theme(*kit_theme),
        );
    }
    if let Some(scope) = &view.scope_label {
        // The name, then the dropdown chevron at the column's end.
        let chevron_x = layout.scope.origin.x + layout.scope.size.x - 24.0;
        let name = text_metrics::fit_chrome(
            cx.backend,
            scope,
            chevron_x - layout.scope.origin.x - 16.0,
            12.0,
        );
        text(
            cx,
            &name,
            layout.scope.origin.x + 12.0,
            layout.scope,
            12.0,
            theme.foreground,
        );
        icon_at(
            cx,
            Icon::ChevronDown,
            chevron_x,
            layout.scope,
            theme.muted_foreground,
        );
    }
    for (tab, rect) in &layout.tabs {
        let active = *tab == view.tab;
        if active {
            cx.backend.fill_round_rect(*rect, 6.0, theme.muted);
        }
        let color = if active {
            theme.foreground
        } else {
            theme.muted_foreground
        };
        text(
            cx,
            &view.tab_label(*tab),
            rect.origin.x + 10.0,
            *rect,
            12.0,
            color,
        );
    }
    if let Some(hint) = view.static_hint() {
        // Only where the whole sentence fits; a narrow panel drops it.
        if text_metrics::measure_chrome(cx.backend, hint, 12.0) <= layout.hint.size.x {
            text(
                cx,
                hint,
                layout.hint.origin.x,
                layout.hint,
                12.0,
                theme.muted_foreground,
            );
        }
    }
    let time = format!(
        "{:.2} s / {:.2} s",
        view.playhead_ms / 1000.0,
        view.clip_ms / 1000.0
    );
    text(
        cx,
        &time,
        layout.time.origin.x + 4.0,
        layout.time,
        12.0,
        theme.muted_foreground,
    );
    if view.playing {
        // Pause: two bars.
        let r = layout.play;
        let (cx0, cy) = (r.origin.x + r.size.x / 2.0, r.origin.y + r.size.y / 2.0);
        cx.backend
            .fill_rect(Rect::xywh(cx0 - 5.0, cy - 6.0, 3.5, 12.0), theme.foreground);
        cx.backend
            .fill_rect(Rect::xywh(cx0 + 1.5, cy - 6.0, 3.5, 12.0), theme.foreground);
    } else {
        icon(cx, Icon::Play, layout.play, theme.foreground);
    }
    let loop_color = if view.looping {
        theme.primary
    } else {
        theme.muted_foreground
    };
    icon(cx, Icon::RefreshCw, layout.looping, loop_color);
    icon(cx, Icon::Minus, layout.zoom_out, theme.muted_foreground);
    icon(cx, Icon::Plus, layout.zoom_in, theme.muted_foreground);
}

fn paint_ruler(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &TimelineLayout,
    view: &MotionTimelineView,
) {
    let step = TICK_STEPS_MS
        .into_iter()
        .find(|step| *step as f32 * view.zoom >= MIN_TICK_PX)
        .unwrap_or(10_000.0);
    let ruler = layout.ruler;
    let last_ms = layout.ms_for_x(ruler.origin.x + ruler.size.x);
    let mut tick = (layout.ms_for_x(ruler.origin.x) / step).floor() * step;
    cx.backend.save();
    cx.backend.clip_rect(ruler);
    while tick <= last_ms {
        let x = layout.x_for_ms(tick);
        let bottom = ruler.origin.y + ruler.size.y;
        line(
            cx,
            theme.border,
            Point2D::new(x, bottom - 6.0),
            Point2D::new(x, bottom),
        );
        text(
            cx,
            &seconds_label(tick),
            x + 3.0,
            ruler,
            10.0,
            theme.muted_foreground,
        );
        tick += step;
    }
    cx.backend.restore();
}

fn paint_lanes(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &TimelineLayout,
    view: &MotionTimelineView,
) {
    let visible = layout.visible_rows();
    cx.backend.save();
    cx.backend.clip_rect(Rect::xywh(
        layout.rect.origin.x,
        layout.lanes.origin.y,
        layout.labels.size.x,
        layout.lanes.size.y,
    ));
    for (row, row_layout) in view.rows[visible.clone()]
        .iter()
        .zip(&layout.rows[visible.clone()])
    {
        paint_label(cx, theme, row, row_layout);
    }
    cx.backend.restore();
    cx.backend.save();
    cx.backend.clip_rect(layout.lanes);
    if let Some(message) = view.empty_message() {
        // Below any row (the selected node's empty lane), not over it.
        let top = layout.lanes.origin.y + layout.rows.len() as f32 * ROW_H - layout.scroll_y;
        text(
            cx,
            message,
            layout.lanes.origin.x + 16.0,
            Rect::xywh(layout.lanes.origin.x, top, layout.lanes.size.x, 32.0),
            12.0,
            theme.muted_foreground,
        );
    }
    let run = Color {
        a: 0.18,
        ..theme.primary
    };
    let iteration = Color {
        a: 0.45,
        ..theme.primary
    };
    for (index, (row, row_layout)) in view
        .rows
        .iter()
        .zip(&layout.rows)
        .enumerate()
        .skip(visible.start)
        .take(visible.len())
    {
        if index % 2 == 1 {
            cx.backend.fill_rect(
                row_layout.lane,
                Color {
                    a: 0.04,
                    ..theme.foreground
                },
            );
        }
        if let TimelineLane::Audio { track, .. } = &row.lane {
            cx.backend.fill_round_rect(
                row_layout.strip,
                4.0,
                if track.muted { theme.muted } else { iteration },
            );
            continue;
        }
        let Some(strip) = row.strip() else {
            continue;
        };
        match &row.lane {
            TimelineLane::Strip { .. } => {
                cx.backend.fill_round_rect(row_layout.strip, 4.0, run);
                cx.backend
                    .fill_round_rect(row_layout.iteration, 4.0, iteration);
            }
            // A sub-track joins its first and last keyframe with a hairline.
            _ => {
                if let (Some((_, first)), Some((_, last))) =
                    (row_layout.keyframes.first(), row_layout.keyframes.last())
                {
                    line(cx, iteration, *first, *last);
                }
            }
        }
        for (keyframe, center) in &row_layout.keyframes {
            let key = op_editor_core::editor_ui_state::TimelineKeyframeRef {
                node_id: strip.node_id.clone(),
                animation: strip.animation,
                keyframe: *keyframe,
            };
            let color = if view.is_selected(&key) {
                theme.primary
            } else {
                theme.foreground
            };
            diamond(cx, *center, KEYFRAME_R, color);
        }
    }
    cx.backend.restore();
}

/// A row's label after its indent; a lane with sub-tracks leads with its
/// chevron, a sub-track reads quieter than its lane.
fn paint_label(cx: &mut PaintCx<'_>, theme: &Theme, row: &TimelineRow, layout: &RowLayout) {
    if let (Some(chevron), TimelineLane::Strip { expanded, .. }) = (layout.chevron, &row.lane) {
        let glyph = if *expanded {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        icon_at(cx, glyph, chevron.origin.x, chevron, theme.muted_foreground);
    }
    let color = match row.lane {
        TimelineLane::Strip { .. } => theme.foreground,
        _ => theme.muted_foreground,
    };
    let right = layout.label.origin.x + layout.label.size.x - 8.0;
    let label = text_metrics::fit_chrome(cx.backend, &row.label, right - layout.label_x, 12.0);
    text(cx, &label, layout.label_x, layout.label, 12.0, color);
}

fn paint_playhead(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &TimelineLayout,
    view: &MotionTimelineView,
) {
    cx.backend.save();
    cx.backend.clip_rect(Rect::xywh(
        layout.lanes.origin.x,
        layout.ruler.origin.y,
        layout.lanes.size.x,
        layout.rect.origin.y + layout.rect.size.y - layout.ruler.origin.y,
    ));
    let x = layout.x_for_ms(view.playhead_ms);
    let top = layout.ruler.origin.y;
    let bottom = layout.rect.origin.y + layout.rect.size.y;
    line(
        cx,
        theme.destructive,
        Point2D::new(x, top),
        Point2D::new(x, bottom),
    );
    diamond(cx, Point2D::new(x, top + 5.0), 5.0, theme.destructive);
    cx.backend.restore();
}

fn paint_scroll_indicators(cx: &mut PaintCx<'_>, theme: &Theme, layout: &TimelineLayout) {
    use jian_core::scroll::ScrollState;
    let width = layout.lanes.size.x;
    let height = layout.lanes.size.y;
    let color = Color {
        a: 0.55,
        ..theme.muted_foreground
    };
    if let Some(thumb) = (ScrollState {
        offset: layout.scroll_y,
    })
    .thumb(height, height + layout.max_scroll_y, height, 24.0)
    {
        cx.backend.fill_round_rect(
            Rect::xywh(
                layout.rect.origin.x + layout.rect.size.x - 4.0,
                layout.lanes.origin.y + thumb.offset,
                3.0,
                thumb.len,
            ),
            1.5,
            color,
        );
    }
    if let Some(thumb) = (ScrollState {
        offset: layout.scroll_x,
    })
    .thumb(width, width + layout.max_scroll_x, width, 24.0)
    {
        cx.backend.fill_round_rect(
            Rect::xywh(
                layout.lanes.origin.x + thumb.offset,
                layout.rect.origin.y + layout.rect.size.y - 4.0,
                thumb.len,
                3.0,
            ),
            1.5,
            color,
        );
    }
}

/// A ruler tick in seconds with only the decimals it needs: `0 s`,
/// `0.25 s`, `0.5 s`, `1 s`.
pub(crate) fn seconds_label(ms: f64) -> String {
    let fixed = format!("{:.2}", ms / 1000.0);
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed} s")
}

fn line(cx: &mut PaintCx<'_>, color: Color, from: Point2D, to: Point2D) {
    cx.backend.stroke_line(from, to, color, 1.0);
}

fn diamond(cx: &mut PaintCx<'_>, center: Point2D, r: f32, color: Color) {
    cx.backend.fill_polygon(
        &[
            Point2D::new(center.x, center.y - r),
            Point2D::new(center.x + r, center.y),
            Point2D::new(center.x, center.y + r),
            Point2D::new(center.x - r, center.y),
        ],
        color,
    );
}

fn icon(cx: &mut PaintCx<'_>, icon: Icon, rect: Rect, color: Color) {
    draw_icon(
        cx.backend,
        icon,
        Point2D::new(
            rect.origin.x + (rect.size.x - 14.0) / 2.0,
            rect.origin.y + (rect.size.y - 14.0) / 2.0,
        ),
        14.0,
        color,
        1.4,
    );
}

/// A 12 px glyph at `x`, vertically centred in `row`.
fn icon_at(cx: &mut PaintCx<'_>, icon: Icon, x: f32, row: Rect, color: Color) {
    draw_icon(
        cx.backend,
        icon,
        Point2D::new(x, row.origin.y + (row.size.y - 12.0) / 2.0),
        12.0,
        color,
        1.4,
    );
}

/// Text vertically centred in `row`, starting at `x`.
fn text(cx: &mut PaintCx<'_>, value: &str, x: f32, row: Rect, size: f32, color: Color) {
    let layout = TextLayout::single_run(
        value,
        "system-ui",
        size,
        color.to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(
        &layout,
        Point2D::new(x, jian_widgets::centered_text_baseline_y(row, size)),
    );
}

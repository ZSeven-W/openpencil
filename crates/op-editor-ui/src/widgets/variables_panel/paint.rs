use super::*;
use crate::widgets::button::paint_button_feedback_wash;
use crate::widgets::property_panel_inputs::{
    kit_theme, paint_color_swatch, paint_input_box, paint_surface_pill,
};
use crate::widgets::property_panel_text_input::{
    paint_text_input_view, paint_text_input_view_value,
};
use crate::widgets::text_metrics;
use crate::widgets::{draw_icon, Icon, PaintCx};
use crate::{Color, Point2D, Rect};
use jian_kit::{paint_element_into, Separator};

const VARIABLE_NAME_PREFIX_STEP: f32 = 8.0;
const VARIABLE_NAME_PREFIX_TEXT_GAP: f32 = 2.0;
const INPUT_RADIUS: f32 = 8.0;
const INPUT_BORDER_WIDTH: f32 = 1.5;
const INPUT_FONT_SIZE: f32 = 13.0;
const INPUT_PADDING_X: f32 = 8.0;
const VALUE_INPUT_MIN_WIDTH: f32 = 96.0;
const VALUE_INPUT_MAX_WIDTH: f32 = 160.0;
const FOOTER_CHEVRON_LABEL_GAP: f32 = 12.0;
/// L/R padding added around a fit-content hover wash (variant-header value) so
/// the highlight hugs `label v` without sitting flush against the glyphs.
const HOVER_WASH_PAD_X: f32 = 6.0;
/// Left-aligned inset of the footer `+ <label> v` content (and the symmetric
/// padding of its hover pill) from the add-variable button's left edge.
const FOOTER_CONTENT_INSET: f32 = 8.0;

fn paint_feedback(
    panel: &VariablesPanel,
    cx: &mut PaintCx<'_>,
    target: VariablesPanelButton,
    rect: Rect,
    radius: f32,
) {
    let hovered = panel.hover == Some(target);
    let pressed = panel.pressed == Some(target);
    if hovered || pressed {
        paint_button_feedback_wash(cx.backend, &panel.theme, rect, radius, hovered, pressed);
    }
}

pub(super) fn paint_panel(panel: &VariablesPanel, cx: &mut PaintCx<'_>, rect: Rect) {
    let theme = panel.theme;
    let labels = panel.labels();
    paint_input_box(
        cx,
        &theme,
        rect,
        PANEL_RADIUS,
        theme.card,
        Some((theme.border, 1.0)),
    );

    let header_bottom = rect.origin.y + HEADER_HEIGHT;
    let column_bottom = header_bottom + COLUMN_HEADER_HEIGHT;
    let footer_top = rect.origin.y + rect.size.y - FOOTER_HEIGHT;
    paint_hairline(cx, &theme, rect.origin.x, header_bottom, rect.size.x);
    paint_hairline(cx, &theme, rect.origin.x, column_bottom, rect.size.x);
    paint_hairline(cx, &theme, rect.origin.x, footer_top, rect.size.x);

    paint_theme_header(panel, cx, rect);
    paint_variant_header(panel, cx, rect, &labels);
    paint_search_row(panel, cx, rect, &labels);
    paint_rows(panel, cx, rect, &labels);
    panel.columns(rect).paint_scrollbar(cx, &theme);
    paint_footer(panel, cx, rect, footer_top, &labels);
    menus::paint_menus(panel, cx, rect, &labels);
}

/// Search filter strip below the column header (TS shows it past 6
/// entries): magnifier icon + live text + caret-at-end while focused
/// + muted placeholder when empty.
fn paint_search_row(
    panel: &VariablesPanel,
    cx: &mut PaintCx<'_>,
    rect: Rect,
    labels: &VariablePanelLabels,
) {
    if !panel.search_visible() {
        return;
    }
    let theme = panel.theme;
    let input = panel.search_input_rect(rect);
    paint_input_box(
        cx,
        &theme,
        input,
        INPUT_RADIUS,
        theme.muted,
        panel
            .search_focus
            .then_some((theme.primary, INPUT_BORDER_WIDTH)),
    );
    let icon_size = 13.0;
    draw_icon(
        cx.backend,
        Icon::Search,
        Point2D::new(
            input.origin.x + 8.0,
            input.origin.y + (input.size.y - icon_size) / 2.0,
        ),
        icon_size,
        theme.muted_foreground,
        1.6,
    );
    let text_x = input.origin.x + 8.0 + icon_size + 7.0;
    let baseline_y = input.origin.y + input.size.y / 2.0 + 4.0;
    // Value + placeholder + caret render through the unified jian TextInputView
    // (family-aware caret, no hand-rolled drift). `search_input` is rebuilt from
    // `panel.search` each frame (variables_panel::for_editor_at), so the caret
    // sits at end-of-text and blinks off the keystroke timestamp.
    paint_text_input_view(
        cx,
        &theme,
        &panel.search_input,
        input,
        12.0,
        text_x - input.origin.x,
        baseline_y,
        panel.now_ms,
        labels.search_placeholder,
        panel.search_focus,
    );
    paint_hairline(
        cx,
        &theme,
        rect.origin.x,
        input.origin.y + input.size.y + 7.0,
        rect.size.x,
    );
}

fn paint_theme_header(panel: &VariablesPanel, cx: &mut PaintCx<'_>, rect: Rect) {
    let theme = panel.theme;
    let active_axis = panel.active_axis_label();
    // The theme-axis tab strip renders through jian Tabs (content-width, Text
    // active style; the active axis gets a trailing chevron because it doubles
    // as the axis-value dropdown trigger). The host keeps the inline-rename
    // overlay, the +Add / Preset / Close buttons, and the hit walker
    // (theme_tab_rect), whose geometry matches content_rects for normal tabs.
    let labels = panel.theme_tab_labels();
    let widths: Vec<f32> = labels
        .iter()
        .map(|l| panel.theme_tab_hit_width(l) + 8.0)
        .collect();
    // Advance with the SAME per-label fn the hit walker (theme_tab_rect) uses,
    // so paint + hit can't drift — even for the inline-rename tab, whose advance
    // differs from width+gap.
    let advances: Vec<f32> = labels
        .iter()
        .map(|l| panel.theme_tab_advance_width(l))
        .collect();
    let tab_rects = jian_widgets::components::tabs::Tabs::content_rects(
        Point2D::new(rect.origin.x + PAD_X - 4.0, rect.origin.y + 6.0),
        &widths,
        &advances,
        32.0,
        0.0,
    );
    let active_idx = labels.iter().position(|l| *l == active_axis).unwrap_or(0);
    let hover = (0..labels.len()).find(|&i| {
        panel.hover == Some(VariablesPanelButton::ThemeTab(i))
            || panel.pressed == Some(VariablesPanelButton::ThemeTab(i))
    });
    header::paint_theme_tabs(cx, &theme, rect, &labels, &tab_rects, active_idx, hover);
    // Inline-rename overlay — an opaque input that covers the renaming tab's
    // label + chevron that jian painted underneath.
    if let Some(renaming) = panel.renaming_theme.as_deref() {
        if let Some(idx) = labels.iter().position(|l| *l == renaming) {
            let input = Rect {
                origin: Point2D::new(tab_rects[idx].origin.x + 2.0, rect.origin.y + 8.0),
                size: Point2D::new(panel.theme_rename_input_width(), 28.0),
            };
            let input_state = panel.rename_text_input(RenameTarget::Theme(renaming));
            let value = input_state.map(|input| input.text()).unwrap_or(renaming);
            paint_text_input(
                cx,
                theme,
                input,
                value,
                input_state,
                INPUT_PADDING_X,
                panel.now_ms,
            );
        }
    }

    let add_theme = panel.add_theme_rect(rect);
    paint_feedback(panel, cx, VariablesPanelButton::AddTheme, add_theme, 8.0);
    draw_icon(
        cx.backend,
        Icon::Plus,
        header::icon_origin(rect, add_theme.origin.x - rect.origin.x + 6.0, 16.0),
        16.0,
        theme.muted_foreground,
        1.8,
    );

    let preset = panel.preset_rect(rect);
    paint_feedback(panel, cx, VariablesPanelButton::PresetMenu, preset, 8.0);
    let preset_label = panel.labels().preset;
    let preset_label_size = 13.0;
    let preset_label_x = preset.origin.x + 29.0;
    draw_icon(
        cx.backend,
        Icon::BookOpen,
        header::icon_origin(rect, preset.origin.x - rect.origin.x + 7.0, 15.0),
        15.0,
        theme.muted_foreground,
        1.6,
    );
    paint_text(
        cx,
        preset_label,
        preset_label_size,
        theme.muted_foreground,
        preset_label_x,
        header::text_baseline(rect, preset_label_size),
    );
    let preset_chevron_x = preset_label_x
        + text_metrics::measure_chrome(cx.backend, preset_label, preset_label_size)
        + 7.0;
    draw_icon(
        cx.backend,
        Icon::ChevronDown,
        header::icon_origin(rect, preset_chevron_x - rect.origin.x, 11.0),
        11.0,
        theme.muted_foreground,
        1.5,
    );

    let close = close_rect(rect);
    paint_feedback(panel, cx, VariablesPanelButton::Close, close, 8.0);
    draw_icon(
        cx.backend,
        Icon::Close,
        header::icon_origin(rect, close.origin.x - rect.origin.x + 5.0, 16.0),
        16.0,
        theme.muted_foreground,
        1.8,
    );
}

fn paint_variant_header(
    panel: &VariablesPanel,
    cx: &mut PaintCx<'_>,
    rect: Rect,
    labels: &VariablePanelLabels,
) {
    let theme = panel.theme;
    let header_bottom = rect.origin.y + HEADER_HEIGHT;
    paint_text(
        cx,
        labels.name,
        13.0,
        theme.muted_foreground,
        rect.origin.x + PAD_X,
        header_bottom + 23.0,
    );

    header::paint_axis_picker(panel, cx, rect);
    let columns = panel.columns(rect);
    cx.backend.save();
    cx.backend.clip_rect(columns.viewport);
    let variants = panel.variant_column_labels();
    let col_w = columns.width;
    for (idx, variant) in variants.iter().enumerate() {
        if !columns.visible(idx) {
            continue;
        }
        let x = columns.origin() + col_w * idx as f32;
        if panel.renaming_variant.as_deref() == Some(*variant) {
            let input_state = panel.rename_text_input(RenameTarget::Variant(variant));
            let value = input_state.map(|input| input.text()).unwrap_or(variant);
            let input = Rect {
                origin: Point2D::new(x - 2.0, header_bottom + 5.0),
                size: Point2D::new((label_width(value, 13.0) + 28.0).max(128.0), 26.0),
            };
            paint_text_input(
                cx,
                theme,
                input,
                value,
                input_state,
                INPUT_PADDING_X,
                panel.now_ms,
            );
        } else {
            let variant_width = text_metrics::measure_chrome(cx.backend, variant, 13.0);
            // Hover/press wash hugs `value v` (+ small L/R padding) instead of
            // washing the whole value-column cell. The hit target stays the
            // wider `variant_header_rect` so the trigger is still easy to click,
            // and the wash is clamped to that hit column so a long variant name
            // can't bleed into the neighbouring variant column.
            let wash_left = x - HOVER_WASH_PAD_X;
            let cell_right = wash_left + col_w.min(176.0);
            let wash_right =
                (wash_left + variant_width + 6.0 + 11.0 + HOVER_WASH_PAD_X * 2.0).min(cell_right);
            let wash = Rect {
                origin: Point2D::new(wash_left, header_bottom + 4.0),
                size: Point2D::new((wash_right - wash_left).max(0.0), 30.0),
            };
            paint_feedback(
                panel,
                cx,
                VariablesPanelButton::VariantHeader(idx),
                wash,
                8.0,
            );
            paint_text(
                cx,
                variant,
                13.0,
                theme.muted_foreground,
                x,
                header_bottom + 23.0,
            );
            draw_icon(
                cx.backend,
                Icon::ChevronDown,
                Point2D::new(x + variant_width + 6.0, header_bottom + 12.0),
                11.0,
                theme.muted_foreground,
                1.5,
            );
        }
    }
    cx.backend.restore();
    paint_feedback(
        panel,
        cx,
        VariablesPanelButton::AddVariant,
        add_variant_rect(rect),
        8.0,
    );
    draw_icon(
        cx.backend,
        Icon::Plus,
        Point2D::new(
            // Center the 16px icon in the 28px hover rect (rect is right-aligned
            // at `right - PAD_X`; inset 6px so the glyph isn't flush-right).
            rect.origin.x + rect.size.x - PAD_X - 22.0,
            header_bottom + 10.0,
        ),
        16.0,
        theme.muted_foreground,
        1.7,
    );
}

fn paint_rows(
    panel: &VariablesPanel,
    cx: &mut PaintCx<'_>,
    rect: Rect,
    labels: &VariablePanelLabels,
) {
    let theme = panel.theme;
    if panel.rows.is_empty() {
        // Filtered-empty vs truly-empty (TS `noMatch` vs `noDefined`).
        let label = if panel.search.is_empty() {
            labels.empty
        } else {
            labels.no_match
        };
        super::empty_state::paint_empty_state(cx, &theme, rect, label);
        return;
    }

    // Rows scroll inside a clipped viewport between the (optional)
    // search strip and the footer.
    let viewport = panel.rows_viewport(rect);
    cx.backend.save();
    cx.backend.clip_rect(viewport);
    let variants = panel.variant_column_labels();
    let active_axis = panel.active_axis_label();
    let columns = panel.columns(rect);
    let scroll = panel.effective_scroll(rect);
    for (idx, var) in panel.rows.iter().enumerate() {
        let y = viewport.origin.y - scroll + ROW_HEIGHT * idx as f32;
        // Cull rows fully outside the viewport.
        if y + ROW_HEIGHT <= viewport.origin.y {
            continue;
        }
        if y >= viewport.origin.y + viewport.size.y {
            break;
        }
        let source = var.source_idx;
        let row_hovered = panel.hover == Some(VariablesPanelButton::Row(source))
            || panel.hover == Some(VariablesPanelButton::RowMenuButton(source));
        let row_pressed = panel.pressed == Some(VariablesPanelButton::Row(source))
            || panel.pressed == Some(VariablesPanelButton::RowMenuButton(source));
        if row_hovered || row_pressed {
            paint_button_feedback_wash(
                cx.backend,
                &theme,
                Rect {
                    origin: Point2D::new(rect.origin.x + 8.0, y + 3.0),
                    size: Point2D::new(rect.size.x - 16.0, ROW_HEIGHT - 6.0),
                },
                8.0,
                row_hovered,
                row_pressed,
            );
        }
        paint_variable_name_cell(panel, cx, rect, var, idx, y);
        cx.backend.save();
        cx.backend.clip_rect(columns.viewport);
        for (variant_idx, variant) in variants.iter().enumerate() {
            if !columns.visible(variant_idx) {
                continue;
            }
            let scalar = panel.variant_scalar_for(var, active_axis, variant);
            let cell_rect = panel.value_cell_rect_at(rect, idx, variant_idx, variants.len().max(1));
            paint_value_cell(panel, cx, var, (source, variant_idx), scalar, cell_rect);
        }
        cx.backend.restore();
        // `⋯` overflow button — TS shows it on row hover only
        // (`opacity-0 group-hover:opacity-100`); it also stays while
        // its menu is open.
        let menu_open_here = panel.row_menu_open == Some(source);
        if row_hovered || menu_open_here {
            let button = panel.row_menu_button_rect(rect, idx);
            if menu_open_here
                || matches!(
                    panel.hover,
                    Some(VariablesPanelButton::RowMenuButton(i)) if i == source
                )
            {
                paint_surface_pill(cx, &theme, button, 8.0, theme.muted);
            }
            draw_icon(
                cx.backend,
                Icon::MoreHorizontal,
                Point2D::new(button.origin.x + 5.5, button.origin.y + 5.5),
                15.0,
                theme.muted_foreground,
                1.6,
            );
        }
    }
    cx.backend.restore();
}

fn paint_variable_name_cell(
    panel: &VariablesPanel,
    cx: &mut PaintCx<'_>,
    rect: Rect,
    var: &VarRow,
    display_idx: usize,
    y: f32,
) {
    let theme = panel.theme;
    let icon = match var.kind {
        VariableKind::Color => Icon::Circle,
        VariableKind::Number => Icon::Hash,
        VariableKind::Boolean | VariableKind::String => Icon::Type,
    };
    draw_icon(
        cx.backend,
        icon,
        Point2D::new(rect.origin.x + PAD_X, y + 14.0),
        15.0,
        theme.muted_foreground,
        1.6,
    );
    let pill = panel.name_cell_rect_at(rect, display_idx);
    paint_surface_pill(cx, &theme, pill, 8.0, theme.muted);
    // Focus indices are UNFILTERED positions.
    let is_editing = panel.editing_name_row == Some(var.source_idx);
    let input_state = panel.name_input_for_row(var.source_idx);
    let name = input_state
        .map(|input| input.text())
        .unwrap_or_else(|| var.name.as_str());
    let text_x = pill.origin.x + 10.0;
    let text_y = pill.origin.y + 20.0;
    if is_editing {
        paint_text_input(
            cx,
            theme,
            pill,
            name,
            input_state,
            text_x - pill.origin.x,
            panel.now_ms,
        );
    } else {
        let display = truncate(name, 24);
        paint_text(cx, "-", 13.0, theme.foreground, text_x, text_y);
        paint_text(
            cx,
            "-",
            13.0,
            theme.foreground,
            text_x + VARIABLE_NAME_PREFIX_STEP,
            text_y,
        );
        paint_text(
            cx,
            &display,
            13.0,
            theme.foreground,
            text_x + VARIABLE_NAME_PREFIX_STEP * 2.0 + VARIABLE_NAME_PREFIX_TEXT_GAP,
            text_y,
        );
    }
}

fn paint_value_cell(
    panel: &VariablesPanel,
    cx: &mut PaintCx<'_>,
    var: &VarRow,
    cell: (usize, usize),
    scalar: Option<&VariableScalar>,
    cell_rect: Rect,
) {
    let theme = panel.theme;
    let origin = Point2D::new(cell_rect.origin.x, cell_rect.origin.y + 10.0);
    match var.kind {
        VariableKind::Color => {
            let rgba = scalar.and_then(scalar_as_color).unwrap_or(Color::WHITE);
            let swatch = Rect {
                origin,
                size: Point2D::new(SWATCH_SIZE, SWATCH_SIZE),
            };
            paint_color_swatch(cx, &theme, swatch, 3.0, rgba, Some(theme.border));
            // Inline hex editing (TS ColorCell's text `<input>`) — the
            // swatch stays painted, the hex label swaps for an input.
            if panel.editing_value_cell == Some(cell) {
                let input_state = panel.value_input_for_cell(cell.0, cell.1);
                let value = input_state.map(|input| input.text()).unwrap_or("#000000");
                let input_rect = Rect {
                    origin: Point2D::new(
                        cell_rect.origin.x + SWATCH_SIZE + 6.0,
                        cell_rect.origin.y + 7.0,
                    ),
                    size: Point2D::new(92.0, 30.0),
                };
                paint_text_input(
                    cx,
                    theme,
                    input_rect,
                    value,
                    input_state,
                    INPUT_PADDING_X,
                    panel.now_ms,
                );
                return;
            }
            let label = scalar
                .and_then(scalar_hex_label)
                .unwrap_or_else(|| "#000000".to_string());
            paint_text(
                cx,
                &label,
                13.0,
                theme.foreground,
                origin.x + 32.0,
                origin.y + 15.0,
            );
            // Opacity derives from a `#rrggbbaa` alpha channel — 100
            // when absent. TS tints a sub-100 value brighter
            // (`text-foreground/80` vs muted).
            let opacity = scalar.and_then(scalar_alpha_percent).unwrap_or(100);
            let opacity_color = if opacity < 100 {
                theme.foreground
            } else {
                theme.muted_foreground
            };
            paint_text(
                cx,
                &format!("{opacity} %"),
                13.0,
                opacity_color,
                origin.x + 118.0,
                origin.y + 15.0,
            );
        }
        _ => {
            let is_editing = panel.editing_value_cell == Some(cell);
            let text = scalar
                .map(scalar_to_label)
                .or_else(|| var.resolved.as_ref().map(scalar_to_label))
                .unwrap_or_else(|| "—".into());
            if is_editing {
                let input_state = panel.value_input_for_cell(cell.0, cell.1);
                let value = input_state.map(|input| input.text()).unwrap_or("");
                let draft_w = text_metrics::measure_chrome(cx.backend, value, INPUT_FONT_SIZE)
                    + INPUT_PADDING_X * 2.0
                    + 8.0;
                let max_cell_w = (cell_rect.size.x - 12.0).max(VALUE_INPUT_MIN_WIDTH);
                let input_w = draft_w
                    .clamp(VALUE_INPUT_MIN_WIDTH, VALUE_INPUT_MAX_WIDTH)
                    .min(max_cell_w);
                let input_rect = Rect {
                    origin: Point2D::new(
                        cell_rect.origin.x - INPUT_PADDING_X,
                        cell_rect.origin.y + 7.0,
                    ),
                    size: Point2D::new(input_w, 30.0),
                };
                paint_text_input(
                    cx,
                    theme,
                    input_rect,
                    value,
                    input_state,
                    INPUT_PADDING_X,
                    panel.now_ms,
                );
                return;
            }
            paint_text(
                cx,
                &truncate(&text, 18),
                13.0,
                theme.foreground,
                origin.x,
                origin.y + 15.0,
            );
        }
    }
}

fn paint_footer(
    panel: &VariablesPanel,
    cx: &mut PaintCx<'_>,
    rect: Rect,
    _footer_top: f32,
    labels: &VariablePanelLabels,
) {
    let theme = panel.theme;
    let button = add_variable_rect(rect);
    let center_y = button.origin.y + button.size.y / 2.0;
    let icon_size = 16.0;
    let label_size = 14.0;
    let chevron_size = 12.0;
    let label_w = text_metrics::measure_chrome(cx.backend, labels.add_variable, label_size);
    let content_w = icon_size + 12.0 + label_w + FOOTER_CHEVRON_LABEL_GAP + chevron_size;
    // Left-align the `+ <label> v` content to the footer's left edge — it used
    // to be centered, which floated the button (and its hover pill) ~20px in
    // from the panel's left. The hover wash hugs the content with a small
    // symmetric inset and starts flush with the rows above.
    let icon_x = button.origin.x + FOOTER_CONTENT_INSET;
    let wash = Rect {
        origin: button.origin,
        // Clamp to the button so a long localized label can't wash past the
        // (fixed-width) hit target.
        size: Point2D::new(
            (content_w + FOOTER_CONTENT_INSET * 2.0).min(button.size.x),
            button.size.y,
        ),
    };
    paint_feedback(panel, cx, VariablesPanelButton::AddVariable, wash, 8.0);
    let label_x = icon_x + icon_size + 12.0;
    let label_baseline_y = center_y + 5.0;
    let chevron_x = label_x + label_w + FOOTER_CHEVRON_LABEL_GAP;
    draw_icon(
        cx.backend,
        Icon::Plus,
        Point2D::new(icon_x, center_y - icon_size / 2.0),
        icon_size,
        theme.muted_foreground,
        1.8,
    );
    paint_text(
        cx,
        labels.add_variable,
        label_size,
        theme.muted_foreground,
        label_x,
        label_baseline_y,
    );
    draw_icon(
        cx.backend,
        Icon::ChevronDown,
        Point2D::new(chevron_x, center_y - chevron_size / 2.0),
        chevron_size,
        theme.muted_foreground,
        1.5,
    );
}

pub(super) fn paint_hairline(cx: &mut PaintCx<'_>, theme: &Theme, x: f32, y: f32, w: f32) {
    let kit = kit_theme(theme, false);
    let rect = Rect {
        origin: Point2D::new(x, y),
        size: Point2D::new(w.max(1.0), 1.0),
    };
    let sep = Separator::horizontal("op-var-hairline")
        .length(rect.size.x)
        .theme(kit);
    let _ = paint_element_into(cx.backend, rect, &kit, sep);
}

fn paint_text_input(
    cx: &mut PaintCx<'_>,
    theme: Theme,
    rect: Rect,
    value: &str,
    input: Option<&jian_core::text_input::TextInputState>,
    padding_x: f32,
    now_ms: u64,
) {
    paint_input_box(
        cx,
        &theme,
        rect,
        INPUT_RADIUS,
        theme.muted,
        Some((theme.primary, INPUT_BORDER_WIDTH)),
    );
    let baseline_y = rect.origin.y + rect.size.y / 2.0 + 4.0;
    if let Some(input) = input {
        paint_text_input_view_value(
            cx,
            &theme,
            input,
            rect,
            INPUT_FONT_SIZE,
            padding_x,
            baseline_y,
            now_ms,
        );
        return;
    }
    let value_x = rect.origin.x + padding_x;
    paint_text(
        cx,
        value,
        INPUT_FONT_SIZE,
        theme.foreground,
        value_x,
        baseline_y,
    );
}

pub(super) fn paint_text(
    cx: &mut PaintCx<'_>,
    text: &str,
    size: f32,
    color: Color,
    x: f32,
    baseline_y: f32,
) {
    let layout = crate::TextLayout::single_run(
        text,
        "system-ui",
        size,
        (color).to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(&layout, Point2D::new(x, baseline_y));
}

fn scalar_as_color(s: &VariableScalar) -> Option<Color> {
    let hex = match s {
        VariableScalar::Str(hex) => hex,
        _ => return None,
    };
    let (r, g, b) = op_editor_core::color_picker::parse_hex_rgb(hex)?;
    Some(Color { r, g, b, a: 1.0 })
}

/// Alpha channel of a `#rrggbbaa` hex as 0-100 (TS
/// `variable-row.tsx getOpacityForTheme`); `None` for non-9-char
/// strings → caller falls back to 100.
fn scalar_alpha_percent(s: &VariableScalar) -> Option<u32> {
    let VariableScalar::Str(hex) = s else {
        return None;
    };
    if !hex.starts_with('#') || hex.len() != 9 {
        return None;
    }
    let alpha = u8::from_str_radix(&hex[7..9], 16).ok()?;
    Some(((alpha as f32 / 255.0) * 100.0).round() as u32)
}

fn scalar_hex_label(s: &VariableScalar) -> Option<String> {
    let VariableScalar::Str(hex) = s else {
        return None;
    };
    if hex.starts_with('#') && hex.len() >= 7 {
        Some(hex[..7].to_string())
    } else {
        Some(hex.clone())
    }
}

fn scalar_to_label(s: &VariableScalar) -> String {
    match s {
        VariableScalar::Str(s) => s.clone(),
        VariableScalar::Num(n) => format!("{n}"),
        VariableScalar::Bool(b) => if *b { "true" } else { "false" }.to_string(),
    }
}

use crate::util::truncate_ellipsis as truncate;

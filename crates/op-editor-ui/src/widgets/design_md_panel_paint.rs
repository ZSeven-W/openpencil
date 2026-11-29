//! Design-MD panel paint helpers — section header/body rows, colour
//! swatches, inline markdown runs, and shared button chrome. Split out
//! of `design_md_panel.rs` to keep that module under the 800-line
//! ceiling. A `#[path]` submodule (declared as a child of
//! `design_md_panel`, not re-exported) so this second `impl
//! DesignMdPanel` block keeps access to the parent's private items
//! (`SectionLayout` / `RenderLine` / theme constants / `t` / `text`).

use super::helpers::{hex_to_color, truncate};
use super::{
    DesignMdPanel, RenderLine, SectionLayout, BODY_INDENT, BTN, CHAR_W, PAD, SECTION_HEADER_H,
};
use crate::widgets::button::paint_button_feedback_wash;
use crate::widgets::design_md_markdown::MdRun;
use crate::widgets::{draw_icon, Icon, PaintCx};
use crate::{Color, Density, Point2D, Rect, TextLayout};
use jian_kit::paint_bridge::paint_element_into;
use jian_kit::prelude::{Badge, BadgeVariant, Button, ButtonSize, Markdown};
use op_editor_core::DesignMdButton;

impl<'a> DesignMdPanel<'a> {
    /// Paint one section's collapsible header row.
    pub(super) fn paint_section_header(&self, cx: &mut PaintCx<'_>, sec: &SectionLayout) {
        cx.backend
            .fill_round_rect(sec.header, 7.0, self.theme.muted);
        let target = DesignMdButton::ToggleSection(sec.index);
        paint_button_feedback_wash(
            cx.backend,
            &self.theme,
            sec.header,
            7.0,
            self.hover == Some(target),
            self.is_pressed(target),
        );
        let chevron = if sec.expanded { "▾" } else { "▸" };
        let baseline = sec.header.origin.y + SECTION_HEADER_H / 2.0 + 4.0;
        self.text(
            cx,
            chevron,
            sec.header.origin.x + 8.0,
            baseline,
            10.0,
            self.theme.muted_foreground,
        );
        self.text(
            cx,
            self.t(sec.title_key),
            sec.header.origin.x + 22.0,
            baseline,
            11.0,
            self.theme.foreground,
        );
    }

    /// Paint one expanded section's body lines.
    pub(super) fn paint_section_body(
        &self,
        cx: &mut PaintCx<'_>,
        panel: Rect,
        sec: &SectionLayout,
    ) {
        let left = panel.origin.x + PAD + BODY_INDENT;
        let mut y = sec.body_top;
        for line in sec.lines.iter() {
            match line {
                RenderLine::Heading(size, runs) => {
                    self.paint_runs(cx, runs, left, y + 12.0, *size, true);
                }
                RenderLine::Body(runs) => {
                    self.paint_runs(cx, runs, left, y + 11.0, 11.0, false);
                }
                RenderLine::Bullet(runs) => {
                    self.text(
                        cx,
                        "•",
                        left - 10.0,
                        y + 11.0,
                        11.0,
                        self.theme.muted_foreground,
                    );
                    self.paint_runs(cx, runs, left, y + 11.0, 11.0, false);
                }
                RenderLine::Color(i) => {
                    self.paint_color_row(cx, panel, *i, y);
                }
                RenderLine::Gap => {}
            }
            y += line.height();
        }
    }

    /// Paint one colour-palette row — swatch + name + hex/role.
    fn paint_color_row(&self, cx: &mut PaintCx<'_>, panel: Rect, index: usize, y: f32) {
        let Some(color) = self
            .spec
            .and_then(|s| s.color_palette.as_ref())
            .and_then(|c| c.get(index))
        else {
            return;
        };
        let left = panel.origin.x + PAD + BODY_INDENT;
        let swatch = Rect {
            origin: Point2D::new(left, y + 3.0),
            size: Point2D::new(16.0, 16.0),
        };
        cx.backend
            .fill_round_rect(swatch, 4.0, hex_to_color(&color.hex));
        cx.backend
            .stroke_round_rect(swatch, 4.0, self.theme.border, 1.0);
        let text_x = left + 24.0;
        self.text(
            cx,
            &truncate(&color.name, 28),
            text_x,
            y + 11.0,
            11.0,
            self.theme.foreground,
        );
        let detail = if color.role.is_empty() {
            color.hex.clone()
        } else {
            format!("{} — {}", color.hex, color.role)
        };
        self.text(
            cx,
            &truncate(&detail, 52),
            text_x,
            y + 22.0,
            10.0,
            self.theme.muted_foreground,
        );
    }

    /// Paint a sequence of inline-styled runs left-to-right. `heading`
    /// brightens plain text; non-headings render plain text muted.
    fn paint_runs(
        &self,
        cx: &mut PaintCx<'_>,
        runs: &[MdRun],
        x: f32,
        baseline: f32,
        size: f32,
        heading: bool,
    ) {
        let mut cur = x;
        for run in runs {
            match run {
                MdRun::Plain(s) => {
                    let color = if heading {
                        self.theme.foreground
                    } else {
                        self.theme.muted_foreground
                    };
                    self.text(cx, s, cur, baseline, size, color);
                    cur += s.chars().count() as f32 * CHAR_W;
                }
                MdRun::Bold(s) => {
                    self.text(cx, s, cur, baseline, size, self.theme.foreground);
                    cur += s.chars().count() as f32 * CHAR_W;
                }
                MdRun::Code(s) => {
                    let w = s.chars().count() as f32 * CHAR_W;
                    let code_rect = Rect {
                        origin: Point2D::new(cur - 2.0, baseline - 10.0),
                        size: Point2D::new(w + 4.0, 14.0),
                    };
                    let kit_theme = self.theme.to_jian_kit_theme(Density::Compact, false);
                    let _ = paint_element_into(
                        cx.backend,
                        code_rect,
                        &kit_theme,
                        Badge::new("design-md-code-span", "")
                            .variant(BadgeVariant::Default)
                            .theme(kit_theme),
                    );
                    cx.backend.fill_round_rect(code_rect, 3.0, self.theme.muted);
                    self.text(cx, s, cur, baseline, size, self.theme.foreground);
                    cur += w + 4.0;
                }
                MdRun::Color(hex) => {
                    let swatch = Rect {
                        origin: Point2D::new(cur, baseline - 9.0),
                        size: Point2D::new(10.0, 10.0),
                    };
                    cx.backend.fill_round_rect(swatch, 2.0, hex_to_color(hex));
                    cx.backend
                        .stroke_round_rect(swatch, 2.0, self.theme.border, 1.0);
                    self.text(cx, hex, cur + 14.0, baseline, size, self.theme.foreground);
                    cur += 14.0 + hex.chars().count() as f32 * CHAR_W;
                }
            }
        }
    }

    /// Paint one square header icon button via `jian_kit::Button`.
    pub(super) fn icon_button(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        icon: Icon,
        hovered: bool,
        pressed: bool,
    ) {
        let mut kit_theme = self.theme.to_jian_kit_theme(Density::Compact, false);
        kit_theme.radius_md = 6.0;
        kit_theme.surface_elevated = self.theme.muted;
        let _ = paint_element_into(
            cx.backend,
            rect,
            &kit_theme,
            Button::new("design-md-icon-btn", "")
                .secondary()
                .size(ButtonSize::Sm)
                .theme(kit_theme),
        );
        cx.backend.fill_round_rect(rect, 6.0, self.theme.muted);
        paint_button_feedback_wash(cx.backend, &self.theme, rect, 6.0, hovered, pressed);
        let icon_size = BTN - 10.0;
        draw_icon(
            cx.backend,
            icon,
            Point2D::new(
                rect.origin.x + (rect.size.x - icon_size) / 2.0,
                rect.origin.y + (rect.size.y - icon_size) / 2.0,
            ),
            icon_size,
            self.theme.foreground,
            1.5,
        );
    }

    pub(super) fn action_button(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        icon: Icon,
        label: &str,
        hovered: bool,
        pressed: bool,
    ) {
        let mut kit_theme = self.theme.to_jian_kit_theme(Density::Compact, false);
        kit_theme.radius_md = 6.0;
        kit_theme.surface_elevated = self.theme.muted;
        let _ = paint_element_into(
            cx.backend,
            rect,
            &kit_theme,
            Button::new("design-md-action-btn", "")
                .secondary()
                .size(ButtonSize::Sm)
                .theme(kit_theme),
        );
        cx.backend.fill_round_rect(rect, 6.0, self.theme.muted);
        cx.backend
            .stroke_round_rect(rect, 6.0, self.theme.border, 1.0);
        paint_button_feedback_wash(cx.backend, &self.theme, rect, 6.0, hovered, pressed);
        let icon_size = 14.0;
        let label_w = cx.backend.measure_text_family(label, 11.0, "system-ui");
        let total_w = icon_size + 6.0 + label_w;
        let start_x = rect.origin.x + ((rect.size.x - total_w) / 2.0).max(6.0);
        draw_icon(
            cx.backend,
            icon,
            Point2D::new(start_x, rect.origin.y + (rect.size.y - icon_size) / 2.0),
            icon_size,
            self.theme.foreground,
            1.5,
        );
        self.text(
            cx,
            label,
            start_x + icon_size + 6.0,
            jian_widgets::centered_text_baseline_y(rect, 11.0),
            11.0,
            self.theme.foreground,
        );
    }

    /// Paint a raw Markdown snippet through `jian_kit::Markdown` into `rect`.
    #[allow(dead_code)]
    pub(super) fn paint_kit_markdown(&self, cx: &mut PaintCx<'_>, rect: Rect, source: &str) {
        let kit_theme = self.theme.to_jian_kit_theme(Density::Compact, false);
        let _ = paint_element_into(
            cx.backend,
            rect,
            &kit_theme,
            Markdown::new("design-md-markdown", source).theme(kit_theme),
        );
    }

    /// Draw one line of text.
    pub(super) fn text(
        &self,
        cx: &mut PaintCx<'_>,
        s: &str,
        x: f32,
        baseline_y: f32,
        size: f32,
        color: Color,
    ) {
        let layout = TextLayout::single_run(
            s,
            "system-ui",
            size,
            (color).to_jian(),
            Point2D::new(0.0, 0.0),
        );
        cx.backend.draw_text(&layout, Point2D::new(x, baseline_y));
    }
}

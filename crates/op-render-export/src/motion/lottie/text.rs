//! Capture shared text layout as pure-Rust SVG glyph outlines using
//! `jian-text` shaping + `skrifa` outline extraction (zero Skia).

use std::fmt::Write;

use jian_core::layout::measure::{FontStyleKind, StyledRun};
use jian_render::JianTextEngine;
use jian_text::{FontSystem, ParagraphSpec, TextAlign, TextShaper};
use op_editor_ui::{
    layout_scene::SceneNode, Color, Point2D, Rect, RenderBackend, TextBaselineRequest, TextLayout,
};
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};

pub(super) fn markup(node: &SceneNode, text_engine: &JianTextEngine) -> Option<String> {
    let mut backend = TextPaths {
        text_engine,
        font_system: FontSystem::new(),
        shaper: TextShaper::new(),
        markup: String::new(),
        complete: true,
    };
    op_editor_ui::widgets::paint_text_node(
        &mut op_editor_ui::widgets::PaintCx {
            backend: &mut backend,
        },
        node,
        node.bounds,
        1.0,
        &None,
    );
    backend.complete.then_some(backend.markup)
}

/// One outlined SVG path emitted by [`outline_text_layout`].
pub(super) struct OutlinedGlyphPath {
    pub(super) d: String,
    pub(super) color: Color,
    pub(super) stroke_width: Option<f32>,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) bounds: [f32; 4],
}

/// Outlines one `TextLayout` positioned at alphabetic baseline `origin` into
/// [`OutlinedGlyphPath`] entries. Used by Lottie vector text export and unit
/// baseline regression tests.
pub(super) fn outline_text_layout(
    layout: &TextLayout,
    origin: Point2D,
    font_system: &mut FontSystem,
    shaper: &mut TextShaper,
) -> Option<Vec<OutlinedGlyphPath>> {
    let mut out = Vec::new();
    let mut x_cursor = origin.x;

    for run in layout.runs() {
        if run.content.is_empty() {
            continue;
        }
        let family = (!run.font_family.is_empty()).then_some(run.font_family.as_str());
        let styled = [StyledRun {
            text: &run.content,
            font_family: family,
            font_size: run.font_size.max(0.5),
            font_weight: run.font_weight,
            font_style: FontStyleKind::Normal,
            letter_spacing: 0.0,
        }];
        let shaped = shaper.shape(
            font_system,
            &ParagraphSpec {
                runs: &styled,
                line_height: 0.0,
                max_width: None,
                align: TextAlign::Start,
                quantize: false,
            },
        );
        let color = Color::from_jian(run.color);
        let mut run_advance = 0.0_f32;
        for line in shaped.lines() {
            run_advance = run_advance.max(line.metrics.advance);
            for glyph_run in &line.runs {
                let Ok(font) =
                    FontRef::from_index(glyph_run.font.bytes(), glyph_run.font.face_index())
                else {
                    return None;
                };
                let outlines = font.outline_glyphs();
                let coords: Vec<NormalizedCoord> = glyph_run
                    .normalized_coords
                    .iter()
                    .copied()
                    .map(NormalizedCoord::from_bits)
                    .collect();
                let size = Size::new(glyph_run.font_size);
                let loc = LocationRef::new(&coords);
                let mut pen = SvgOutlinePen::default();
                for g in &glyph_run.glyphs {
                    if let Some(outline) = outlines.get(GlyphId::from(g.id)) {
                        pen.origin_x = x_cursor + g.x;
                        // `origin.y` is the alphabetic baseline; font Y points up.
                        pen.origin_y = origin.y + (g.y - glyph_run.baseline);
                        let _ = outline.draw(DrawSettings::unhinted(size, loc), &mut pen);
                    }
                }
                if !pen.d.is_empty() {
                    let bounds = pen.bounds.unwrap_or([0.0; 4]);
                    out.push(OutlinedGlyphPath {
                        d: pen.d,
                        color,
                        stroke_width: None,
                        bounds,
                    });
                }
            }
        }
        x_cursor += run_advance;
    }

    Some(out)
}

#[derive(Default)]
struct SvgOutlinePen {
    d: String,
    origin_x: f32,
    origin_y: f32,
    bounds: Option<[f32; 4]>,
}

impl SvgOutlinePen {
    fn map(&mut self, x: f32, y: f32) -> (f32, f32) {
        let sx = self.origin_x + x;
        let sy = self.origin_y - y;
        self.bounds = Some(match self.bounds {
            Some([l, t, r, b]) => [l.min(sx), t.min(sy), r.max(sx), b.max(sy)],
            None => [sx, sy, sx, sy],
        });
        (sx, sy)
    }
}

impl OutlinePen for SvgOutlinePen {
    fn move_to(&mut self, x: f32, y: f32) {
        let (sx, sy) = self.map(x, y);
        let _ = write!(self.d, "M{sx:.3} {sy:.3}");
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (sx, sy) = self.map(x, y);
        let _ = write!(self.d, "L{sx:.3} {sy:.3}");
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (cx, cy) = self.map(cx0, cy0);
        let (sx, sy) = self.map(x, y);
        let _ = write!(self.d, "Q{cx:.3} {cy:.3} {sx:.3} {sy:.3}");
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (c0x, c0y) = self.map(cx0, cy0);
        let (c1x, c1y) = self.map(cx1, cy1);
        let (sx, sy) = self.map(x, y);
        let _ = write!(
            self.d,
            "C{c0x:.3} {c0y:.3} {c1x:.3} {c1y:.3} {sx:.3} {sy:.3}"
        );
    }

    fn close(&mut self) {
        self.d.push('Z');
    }
}

struct TextPaths<'a> {
    text_engine: &'a JianTextEngine,
    font_system: FontSystem,
    shaper: TextShaper,
    markup: String,
    complete: bool,
}

impl TextPaths<'_> {
    fn emit_path(&mut self, d: &str, color: Color, width: Option<f32>) {
        let c = format!(
            "rgb({},{},{})",
            (color.r * 255.0).round(),
            (color.g * 255.0).round(),
            (color.b * 255.0).round()
        );
        let style = width
            .map(|w| {
                format!(
                    r#"fill="none" stroke="{c}" stroke-width="{w}" stroke-opacity="{}""#,
                    color.a
                )
            })
            .unwrap_or_else(|| format!(r#"fill="{c}" fill-opacity="{}""#, color.a));
        let _ = write!(self.markup, r#"<path d="{d}" {style}/>"#);
    }
}

impl RenderBackend for TextPaths<'_> {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}

    fn fill_rect(&mut self, r: Rect, c: Color) {
        let d = format!(
            "M{} {}H{}V{}H{}Z",
            r.origin.x,
            r.origin.y,
            r.origin.x + r.size.x,
            r.origin.y + r.size.y,
            r.origin.x
        );
        self.emit_path(&d, c, None);
    }

    fn stroke_rect(&mut self, r: Rect, c: Color, w: f32) {
        let d = format!(
            "M{} {}H{}V{}H{}Z",
            r.origin.x,
            r.origin.y,
            r.origin.x + r.size.x,
            r.origin.y + r.size.y,
            r.origin.x
        );
        self.emit_path(&d, c, Some(w));
    }

    fn fill_round_rect(&mut self, r: Rect, _radius: f32, c: Color) {
        self.fill_rect(r, c);
    }

    fn stroke_round_rect(&mut self, r: Rect, _radius: f32, c: Color, w: f32) {
        self.stroke_rect(r, c, w);
    }

    fn stroke_line(&mut self, a: Point2D, b: Point2D, c: Color, w: f32) {
        let d = format!("M{} {}L{} {}", a.x, a.y, b.x, b.y);
        self.emit_path(&d, c, Some(w));
    }

    fn stroke_svg_path(&mut self, _d: &str, _p: Point2D, _s: f32, _c: Color, _w: f32) {
        self.complete = false;
    }

    fn draw_text(&mut self, layout: &TextLayout, origin: Point2D) {
        if let Some(paths) =
            outline_text_layout(layout, origin, &mut self.font_system, &mut self.shaper)
        {
            for item in paths {
                self.emit_path(&item.d, item.color, item.stroke_width);
            }
        } else {
            self.complete = false;
        }
    }

    fn clip_rect(&mut self, _r: Rect) {
        self.complete = false;
    }
    fn save(&mut self) {}
    fn restore(&mut self) {}
    fn translate(&mut self, _p: Point2D) {
        self.complete = false;
    }
    fn resize(&mut self, _w: u32, _h: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
    fn measure_text(&mut self, t: &str, s: f32) -> f32 {
        self.text_engine
            .measure_text_family_styled(t, s, "", 400, false)
    }
    fn measure_text_weighted(&mut self, t: &str, s: f32, w: u16) -> f32 {
        self.text_engine
            .measure_text_family_styled(t, s, "", w, false)
    }
    fn text_ascent(&mut self, s: f32, w: u16) -> f32 {
        self.text_engine.text_ascent_family(s, "", w)
    }
    fn text_ascent_family(&mut self, s: f32, f: &str, w: u16) -> f32 {
        self.text_engine.text_ascent_family(s, f, w)
    }
    fn text_first_baseline(&mut self, r: &TextBaselineRequest<'_>) -> f32 {
        self.text_engine.text_first_baseline(r)
    }
    fn measure_text_styled(&mut self, t: &str, s: f32, w: u16, i: bool) -> f32 {
        self.text_engine.measure_text_family_styled(t, s, "", w, i)
    }
    fn measure_text_family(&mut self, t: &str, s: f32, f: &str) -> f32 {
        self.text_engine
            .measure_text_family_styled(t, s, f, 400, false)
    }
    fn measure_text_family_styled(&mut self, t: &str, s: f32, f: &str, w: u16, i: bool) -> f32 {
        self.text_engine.measure_text_family_styled(t, s, f, w, i)
    }
}

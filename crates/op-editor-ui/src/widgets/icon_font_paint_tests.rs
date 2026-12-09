use super::paint_icon_font_node;
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout};

/// Generated icon font (see `vendor/jian/crates/jian-text/tests/fixtures/
/// make_icon_ligature_font.py`): family "Jian Icon Test", 960-unit em,
/// `liga` for `home` / `add_circle`, `U+E88A` for `home`.
const FIXTURE: &[u8] = include_bytes!(
    "../../../../vendor/jian/crates/jian-text/tests/fixtures/icon_ligature_test.ttf"
);

#[derive(Debug, Clone, PartialEq)]
struct PathFill {
    d: String,
    top_left: Point2D,
    size: f32,
    viewbox: f32,
    color: Color,
}

#[derive(Default)]
struct RecordingBackend {
    fills: Vec<PathFill>,
    strokes: usize,
}

impl RenderBackend for RecordingBackend {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {}
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {}
    fn save(&mut self) {}
    fn restore(&mut self) {}
    fn translate(&mut self, _: Point2D) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {}
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {
        self.strokes += 1;
    }
    fn fill_svg_path(&mut self, d: &str, top_left: Point2D, size: f32, viewbox: f32, color: Color) {
        self.fills.push(PathFill {
            d: d.to_string(),
            top_left,
            size,
            viewbox,
            color,
        });
    }
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
}

const BLUE: Color = Color {
    r: 0.0,
    g: 0.4,
    b: 1.0,
    a: 1.0,
};

fn paint(family: &str, name: &str, rect: Rect) -> RecordingBackend {
    jian_text::register_imported_font(FIXTURE.to_vec()).expect("register fixture");
    let mut backend = RecordingBackend::default();
    paint_icon_font_node(&mut backend, family, name, rect, Some(BLUE));
    backend
}

#[test]
fn icon_font_ligature_paints_the_glyph_in_the_fill_colour() {
    let backend = paint("Jian Icon Test", "home", Rect::xywh(10.0, 20.0, 24.0, 24.0));
    assert_eq!(backend.strokes, 0);
    let [fill] = backend.fills.as_slice() else {
        panic!("one glyph fill, got {:?}", backend.fills);
    };
    let home = jian_text::resolve_icon_glyph("Jian Icon Test", "home");
    assert_eq!(fill.d, &*home.glyph().expect("home glyph").path);
    assert_eq!(fill.top_left, Point2D::new(10.0, 20.0));
    assert_eq!(fill.size, 24.0);
    assert_eq!(fill.viewbox, 960.0);
    assert_eq!(fill.color, BLUE);
}

#[test]
fn icon_font_glyph_is_a_centred_square_of_the_short_side() {
    let backend = paint("Jian Icon Test", "U+E88A", Rect::xywh(0.0, 0.0, 48.0, 24.0));
    let [fill] = backend.fills.as_slice() else {
        panic!("one glyph fill, got {:?}", backend.fills);
    };
    assert_eq!(fill.top_left, Point2D::new(12.0, 0.0));
    assert_eq!(fill.size, 24.0);
    assert_eq!(fill.viewbox, 960.0);
}

#[test]
fn unavailable_icon_font_or_glyph_paints_the_missing_icon_box() {
    for (family, name) in [
        ("Jian Icon Font Not Installed", "home"),
        ("Jian Icon Test", "no_such_icon"),
    ] {
        let backend = paint(family, name, Rect::xywh(0.0, 0.0, 24.0, 24.0));
        let [fill] = backend.fills.as_slice() else {
            panic!("{family}: one fallback fill, got {:?}", backend.fills);
        };
        assert_eq!(fill.d, jian_text::MISSING_ICON_PATH, "{family}");
        assert_eq!(fill.viewbox, jian_text::MISSING_ICON_VIEWBOX);
        assert_eq!(fill.color.a, jian_text::MISSING_ICON_ALPHA);
        assert_eq!(fill.color.b, BLUE.b);
    }
}

#[test]
fn lucide_keeps_the_svg_catalog_path() {
    let backend = paint("lucide", "house", Rect::xywh(0.0, 0.0, 24.0, 24.0));
    assert!(backend.strokes > 0, "lucide paints catalog strokes");
    assert!(backend
        .fills
        .iter()
        .all(|fill| fill.d != jian_text::MISSING_ICON_PATH));
}

//! Canvas painting for canonical `icon_font` nodes.
//!
//! Two sources, picked by `iconFontFamily`:
//! - SVG catalogs (`lucide`, `feather`, `simple-icons`): the Iconify path
//!   data in [`super::icon_catalog`], with the built-in lucide glyphs as a
//!   backstop. Unknown catalog names stay unpainted, because models invent
//!   lucide names and a stand-in glyph would read as a real icon.
//! - Icon fonts (every other family, e.g. "Material Symbols Rounded"): the
//!   glyph `iconFontName` resolves to through the font's ligature / code
//!   point / glyph-name tables (`jian_text::resolve_icon_glyph`), filled
//!   with the node's colour. When the font is not installed or imported, or
//!   the name maps to no glyph, a dimmed "missing icon" box paints instead,
//!   so the node is visibly broken rather than silently blank; the missing
//!   family is also listed by the missing-fonts prompt.

use super::icons::{draw_icon, draw_icon_catalog_entry, Icon};
use crate::{Color, Point2D, RenderBackend};

const DEFAULT_ICON_COLOR: Color = Color {
    r: 0.39,
    g: 0.45,
    b: 0.55,
    a: 1.0,
};

/// Paint a canonical `icon_font` node by family + name, scaled into
/// `rect` with aspect preserved (a `min(w, h)` square, centred).
pub fn paint_icon_font_node(
    backend: &mut dyn RenderBackend,
    family: &str,
    name: &str,
    rect: crate::Rect,
    fill: Option<Color>,
) {
    let (x, y, size) =
        jian_text::icon_square(rect.origin.x, rect.origin.y, rect.size.x, rect.size.y);
    if size <= 0.0 {
        return;
    }
    let color = fill.unwrap_or(DEFAULT_ICON_COLOR);
    let top_left = Point2D::new(x, y);
    let family = match family.trim() {
        "" => "lucide",
        trimmed => trimmed,
    };
    if !jian_ops_schema::node::icon_font::is_svg_catalog_icon_family(Some(family)) {
        paint_icon_font_glyph(backend, family, name, top_left, size, color);
        return;
    }
    let stroke_width = (size / 24.0 * 2.0).max(1.0);
    if let Some(icon) = super::icon_catalog::lookup_icon(family, name) {
        draw_icon_catalog_entry(backend, icon, top_left, size, color, stroke_width);
        return;
    }
    // Web only: the core catalog is fetched lazily, and historically only
    // the icon picker asked for it — a document full of `icon_font` nodes
    // painted unresolved dots forever unless the picker was opened. The
    // paint that misses the catalog now requests the fetch itself (same
    // seam the prompt-center and scene-template paints use); the install
    // wakes a repaint and the glyphs resolve.
    #[cfg(all(target_arch = "wasm32", feature = "runtime-icon-catalog"))]
    if !super::icon_catalog::core_catalog_loaded() {
        op_editor_core::web_assets::request(super::icon_catalog::ICONIFY_CORE_ROUTE);
    }
    if family.eq_ignore_ascii_case("lucide") {
        if let Some(icon) = Icon::from_name(name) {
            draw_icon(backend, icon, top_left, size, color, stroke_width);
        }
    }
}

/// Fill an icon font's glyph for `name`, or the "missing icon" box.
fn paint_icon_font_glyph(
    backend: &mut dyn RenderBackend,
    family: &str,
    name: &str,
    top_left: Point2D,
    size: f32,
    color: Color,
) {
    let lookup = jian_text::resolve_icon_glyph(family, name);
    let (d, viewbox, alpha) = lookup.paint_path();
    let color = Color {
        a: color.a * alpha,
        ..color
    };
    backend.fill_svg_path_with_fill_rule(d, top_left, size, viewbox, color, false);
}

#[cfg(test)]
#[path = "icon_font_paint_tests.rs"]
mod tests;

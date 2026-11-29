//! Verify `RenderBackend::draw_text` rasterizes ASCII and CJK glyphs through
//! `jian-text` + `jian-render` on the headless `wgpu` desktop renderer.

use jian_core::scene::Color as JianColor;
use op_editor_ui::{Color, Point2D, RenderBackend, TextLayout};
use op_host_native::WgpuDesktopRenderer;

fn count_dark_pixels(pixels: &[u8], stride: usize, x0: i32, y0: i32, x1: i32, y1: i32) -> usize {
    let mut darks = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let off = (y as usize) * stride + (x as usize) * 4;
            if pixels[off] < 240 && pixels[off + 1] < 240 && pixels[off + 2] < 240 {
                darks += 1;
            }
        }
    }
    darks
}

#[test]
fn ascii_and_cjk_text_paints_visible_glyphs() {
    let mut renderer =
        WgpuDesktopRenderer::new_headless(400, 100, 1.0).expect("headless wgpu renderer");
    let layout = TextLayout::single_run(
        "Hello 你好",
        "",
        24.0,
        JianColor::rgb(0, 0, 0),
        Point2D::new(10.0, 30.0),
    );
    let pixels = renderer
        .paint_to_rgba8_with_clear(Color::WHITE, |backend: &mut dyn RenderBackend| {
            backend.draw_text(&layout, Point2D::ZERO);
        })
        .expect("wgpu text smoke frame");

    let stride = 400 * 4;
    let darks = count_dark_pixels(&pixels, stride, 10, 5, 380, 75);
    assert!(
        darks > 50,
        "expected glyph rasterization in expected band, got {darks} dark pixels"
    );
}

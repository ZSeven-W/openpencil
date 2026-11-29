//! Bake Home's single-screen previews from the real first template board.

use std::io::Cursor;

use op_editor_ui::widgets::{canvas_viewport_paint, PaintCx};
use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_host_native::{DecodedImageStore, WgpuDesktopRenderer};

fn main() {
    let out = std::env::args().nth(1).expect("preview output directory");
    for (id, scale) in [
        ("coffee-order-app", 1.0_f32),
        ("coffee-counter-desktop", 0.5),
    ] {
        let source = op_editor_core::scene_template_catalog::scene_template_document(id).unwrap();
        let doc = op_pen_loader::load_canonical(source).unwrap().value;
        let state = op_editor_core::EditorState::from_document(doc);
        let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
        let node = &scene.active_page().unwrap().children[0];
        let bounds = node.aggregate_bounds();
        let size = Point2D::new(bounds.size.x * scale, bounds.size.y * scale);
        let w = (size.x.round() as u32).max(1);
        let h = (size.y.round() as u32).max(1);
        let mut renderer = WgpuDesktopRenderer::new_headless(w, h, 1.0).unwrap();
        let mut store = DecodedImageStore::new();
        let mut rgba = Vec::new();
        for _ in 0..6 {
            rgba = renderer
                .paint_to_rgba8_with_clear(Color::WHITE, |frame: &mut dyn RenderBackend| {
                    canvas_viewport_paint::paint_node(
                        &mut PaintCx { backend: frame },
                        node,
                        Point2D::new(-bounds.origin.x * scale, -bounds.origin.y * scale),
                        scale,
                        Rect {
                            origin: Point2D::ZERO,
                            size,
                        },
                    );
                })
                .unwrap();
            for pending in
                op_editor_ui::widgets::canvas_viewport_image::take_pending_decodes(usize::MAX)
            {
                if let Some((image, covers)) =
                    op_editor_ui::widgets::canvas_viewport_image::cached_bytes_for(pending.id)
                        .and_then(|bytes| {
                            op_host_native::decode_raster_capped(&bytes, pending.max_edge_px)
                        })
                {
                    store.install_raster_image(pending.id, image, covers);
                    op_editor_ui::widgets::canvas_viewport_image::mark_decode_done(pending.id);
                }
            }
        }
        let img = image::RgbaImage::from_raw(w, h, rgba).expect("valid RGBA image");
        let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
        let mut jpeg = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92);
        encoder
            .encode_image(&image::DynamicImage::ImageRgb8(rgb))
            .unwrap();
        let _ = Cursor::new(&jpeg);
        let path = format!("{out}/{id}-single.jpg");
        std::fs::write(&path, &jpeg).unwrap();
        println!("Baked {path}: {}x{}", size.x, size.y);
    }
}

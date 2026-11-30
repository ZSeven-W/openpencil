use super::*;
use crate::test_support::{filled_rect, scene_with};
use op_editor_ui::layout_scene::{
    BlurEffect, DropShadow, Effect, NodeKind, SceneFillType, SceneGradient, SceneGradientStop,
    SceneNode, SceneShader,
};
use op_editor_ui::{Color, Rect};

fn sample_export_scene() -> LayoutScene {
    let mut bg = filled_rect(
        "bg",
        0.0,
        0.0,
        120.0,
        80.0,
        Color {
            r: 0.15,
            g: 0.35,
            b: 0.85,
            a: 1.0,
        },
    );
    bg.corner_radius = 12.0;

    let mut badge = SceneNode::leaf("badge", NodeKind::Ellipse);
    badge.bounds = Rect::xywh(16.0, 16.0, 32.0, 32.0);
    badge.fill_type = SceneFillType::LinearGradient;
    badge.gradient = Some(SceneGradient::Linear {
        angle_deg: 90.0,
        opacity: 1.0,
        stops: vec![
            SceneGradientStop {
                offset: 0.0,
                color: Color {
                    r: 1.0,
                    g: 0.4,
                    b: 0.2,
                    a: 1.0,
                },
            },
            SceneGradientStop {
                offset: 1.0,
                color: Color {
                    r: 1.0,
                    g: 0.85,
                    b: 0.1,
                    a: 1.0,
                },
            },
        ],
    });

    // Topmost-first ordering: badge sits above bg.
    scene_with(vec![badge, bg])
}

#[test]
fn unpremultiply_rgba8_restores_straight_alpha_channels() {
    let mut px = [
        0, 0, 0, 0, // transparent
        200, 100, 50, 255, // opaque
        128, 64, 0, 128, // ~50% premultiplied -> ~(255, 128, 0, 128)
    ];
    unpremultiply_rgba8(&mut px);
    assert_eq!(&px[0..4], &[0, 0, 0, 0]);
    assert_eq!(&px[4..8], &[200, 100, 50, 255]);
    assert_eq!(px[8], 255);
    assert!((i16::from(px[9]) - 128).abs() <= 1);
    assert_eq!(px[10], 0);
    assert_eq!(px[11], 128);
}

#[test]
fn wgpu_end_to_end_exports_png_jpeg_and_lossy_lossless_webp_without_skia() {
    let mut rasterizer =
        WgpuSceneRasterizer::new_headless().expect("headless wgpu rasterizer initializes");
    let scene = sample_export_scene();
    let page = scene.active_page().expect("active page");

    // 1. PNG @2x (240x160)
    let png_bytes = render_page_raster_bytes_wgpu(&mut rasterizer, page, RasterFormat::Png, 2.0)
        .expect("wgpu PNG export");
    assert_eq!(
        &png_bytes[..8],
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
    );
    let decoder = png::Decoder::new(std::io::Cursor::new(&png_bytes));
    let mut reader = decoder.read_info().expect("read PNG info");
    let mut png_pixels = vec![0u8; reader.output_buffer_size().expect("PNG buffer size")];
    let png_info = reader
        .next_frame(&mut png_pixels)
        .expect("decode PNG frame");
    assert_eq!((png_info.width, png_info.height), (240, 160));
    let opaque_count = png_pixels[..png_info.buffer_size()]
        .chunks_exact(4)
        .filter(|px| px[3] > 200)
        .count();
    assert!(
        opaque_count > 10_000,
        "expected painted scene pixels in wgpu PNG, got {opaque_count}"
    );
    // Sample centre of blue background rect (logical 90, 40 -> physical 180, 80).
    let idx = (80 * 240 + 180) * 4;
    let bg_px = &png_pixels[idx..idx + 4];
    assert!(
        bg_px[2] > 180 && bg_px[0] < 80 && bg_px[3] == 255,
        "expected blue background pixel, got {bg_px:?}"
    );

    // 2. JPEG @1x (120x80)
    let jpg_bytes = render_page_raster_bytes_wgpu(&mut rasterizer, page, RasterFormat::Jpeg, 1.0)
        .expect("wgpu JPEG export");
    assert_eq!(&jpg_bytes[..3], &[0xFF, 0xD8, 0xFF]);
    assert_eq!(&jpg_bytes[jpg_bytes.len() - 2..], &[0xFF, 0xD9]);
    let parsed_jpg =
        krilla::image::Image::from_jpeg(jpg_bytes.into(), true).expect("parse wgpu JPEG");
    assert_eq!(parsed_jpg.size(), (120, 80));

    let decode_webp_rgba = |bytes: &[u8]| -> (Vec<u8>, u32, u32) {
        let mut decoder =
            image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).expect("WebP decoder");
        let (w, h) = decoder.dimensions();
        let mut raw = vec![0u8; decoder.output_buffer_size().expect("WebP buffer size")];
        decoder.read_image(&mut raw).expect("decode WebP");
        if decoder.has_alpha() {
            (raw, w, h)
        } else {
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for rgb in raw.chunks_exact(3) {
                rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
            (rgba, w, h)
        }
    };

    // 3. WebP (default API path) @1x
    let webp_lossy = render_page_webp_bytes_wgpu(
        &mut rasterizer,
        page,
        WebpMode::Lossy { quality: 92.0 },
        1.0,
    )
    .expect("wgpu WebP export");
    assert_eq!(&webp_lossy[0..4], b"RIFF");
    assert_eq!(&webp_lossy[8..12], b"WEBP");
    assert!(
        &webp_lossy[12..16] == b"VP8L"
            || &webp_lossy[12..16] == b"VP8 "
            || &webp_lossy[12..16] == b"VP8X",
        "expected VP8L/VP8/VP8X chunk, got {:?}",
        &webp_lossy[12..16]
    );
    let (lossy_px, lw, lh) = decode_webp_rgba(&webp_lossy);
    assert_eq!((lw, lh), (120, 80));
    assert!(lossy_px.chunks_exact(4).filter(|p| p[3] > 200).count() > 3_000);

    // 4. WebP lossless (VP8L) @1x
    let webp_lossless = render_page_webp_bytes_wgpu(&mut rasterizer, page, WebpMode::Lossless, 1.0)
        .expect("wgpu lossless WebP export");
    assert_eq!(&webp_lossless[0..4], b"RIFF");
    assert_eq!(&webp_lossless[8..12], b"WEBP");
    assert_eq!(&webp_lossless[12..16], b"VP8L");
    let (lossless_px, llw, llh) = decode_webp_rgba(&webp_lossless);
    assert_eq!((llw, llh), (120, 80));
    let ll_idx = (40 * 120 + 90) * 4;
    assert!(
        lossless_px[ll_idx + 2] > 180 && lossless_px[ll_idx + 3] == 255,
        "expected blue background pixel in VP8L WebP"
    );
}

#[test]
fn wgpu_end_to_end_krilla_pdf_combines_vectors_text_and_2x_local_raster_fallbacks() {
    let mut rasterizer =
        WgpuSceneRasterizer::new_headless().expect("headless wgpu rasterizer initializes");

    let mut shader_node = SceneNode::leaf("shader-card", NodeKind::Rect);
    shader_node.bounds = Rect::xywh(0.0, 0.0, 64.0, 48.0);
    shader_node.fill_type = SceneFillType::Shader;
    shader_node.shader = Some(SceneShader {
        sample_time: None,
        sksl:
            "uniform float2 size; half4 main(float2 p){ return half4(p.x/size.x, 0.2, 0.8, 1.0); }"
                .into(),
        uniforms: Vec::new(),
        opacity: 1.0,
        fallback: Color {
            r: 0.4,
            g: 0.2,
            b: 0.8,
            a: 1.0,
        },
    });

    let mut mesh_node = SceneNode::leaf("mesh-card", NodeKind::Rect);
    mesh_node.bounds = Rect::xywh(80.0, 0.0, 64.0, 48.0);
    mesh_node.fill_type = SceneFillType::MeshGradient;
    mesh_node.gradient = Some(SceneGradient::Mesh {
        rows: 2,
        cols: 2,
        colors: vec![
            Color {
                r: 0.9,
                g: 0.2,
                b: 0.3,
                a: 1.0,
            },
            Color {
                r: 0.2,
                g: 0.3,
                b: 0.9,
                a: 1.0,
            },
            Color {
                r: 0.1,
                g: 0.8,
                b: 0.4,
                a: 1.0,
            },
            Color {
                r: 0.95,
                g: 0.85,
                b: 0.15,
                a: 1.0,
            },
        ],
        opacity: 1.0,
    });

    let mut blur_node = filled_rect(
        "blur-card",
        0.0,
        64.0,
        64.0,
        40.0,
        Color {
            r: 0.2,
            g: 0.6,
            b: 0.9,
            a: 0.9,
        },
    );
    blur_node
        .effects
        .push(Effect::Blur(BlurEffect { radius: 6.0 }));

    let mut shadow_node = filled_rect(
        "shadow-card",
        80.0,
        64.0,
        64.0,
        40.0,
        Color {
            r: 0.95,
            g: 0.95,
            b: 0.98,
            a: 1.0,
        },
    );
    shadow_node.corner_radius = 8.0;
    shadow_node.effects.push(Effect::DropShadow(DropShadow {
        offset_x: 0.0,
        offset_y: 4.0,
        blur: 10.0,
        color: Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.35,
        },
        inner: false,
    }));

    let vector_rect = filled_rect(
        "vector-badge",
        0.0,
        120.0,
        60.0,
        24.0,
        Color {
            r: 0.1,
            g: 0.7,
            b: 0.3,
            a: 1.0,
        },
    );

    let mut label = SceneNode::leaf("vector-title", NodeKind::Text);
    label.bounds = Rect::xywh(70.0, 120.0, 120.0, 24.0);
    label.text = Some("Pure Rust PDF".into());
    label.font_size = 14.0;
    label.fill = Some(Color::BLACK);

    let scene = scene_with(vec![
        label,
        vector_rect,
        shadow_node,
        blur_node,
        mesh_node,
        shader_node,
    ]);

    let mut opts = KrillaPdfOptions::default();
    opts.serialize_settings.compress_content_streams = false;
    opts.serialize_settings.pretty = true;

    let pdf_bytes = render_scene_pdf_bytes_with_wgpu(&mut rasterizer, &scene, &mut opts)
        .expect("end-to-end wgpu + krilla PDF export");

    assert_eq!(&pdf_bytes[..5], b"%PDF-");
    assert!(pdf_bytes[pdf_bytes.len().saturating_sub(16)..]
        .windows(5)
        .any(|w| w == b"%%EOF"));

    let pdf_text = String::from_utf8_lossy(&pdf_bytes);
    // 4 non-vector effect/fill nodes produce real wgpu @2x PNG Image XObjects
    // (128x96 / 128x80 px at @2x!).
    assert!(
        pdf_text.matches("/Subtype /Image").count() >= 4,
        "expected >= 4 embedded @2x wgpu PNG XObjects"
    );
    assert!(
        pdf_text.contains("/Width 128"),
        "expected @2x (64pt -> 128px) local raster XObject width"
    );
    assert!(
        pdf_text.contains("BT\n") || pdf_text.contains("BT "),
        "sibling text node must remain native selectable PDF text"
    );
    assert!(
        pdf_text.contains(" m\n") || pdf_text.contains(" re\n") || pdf_text.contains(" f\n"),
        "sibling vector rect must emit native PDF vector operators"
    );
}

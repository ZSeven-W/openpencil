//! Automated pure-Rust export performance, fidelity, and safety-cap benchmark
//! suite covering Program I spec §4.3 / §4.4 workloads:
//! - `1920x1080` PNG (`wgpu` headless + pure-Rust `png`)
//! - `4096x4096` PNG (`16.77 MPx` stress workload)
//! - 10-page vector + `@2x` `wgpu` local-raster fallback `krilla` PDF
//! - `image-webp` lossless (`VP8L`, bit-exact RGBA8 round-trip, MIT/Apache-2.0)
//! - `16,384 px` per-side and `64 MPx` total OOM cap enforcement
//!
//! Run in release mode with `--nocapture` to collect wall-clock timings:
//! `cargo +stable test --release -p op-render-export --test export_perf_fidelity -- --nocapture`

use std::io::Cursor;
use std::sync::Mutex;
use std::time::Instant;

static EXPORT_PERF_WGPU_LOCK: Mutex<()> = Mutex::new(());

use op_editor_ui::layout_scene::{
    BlurEffect, DropShadow, Effect, LayoutScene, NodeKind, SceneFillType, SceneGradient,
    SceneGradientStop, SceneNode, ScenePage, SceneShader, SceneStroke, SceneStrokeAlign,
};
use op_editor_ui::{Color, Rect};
use op_render_export::{
    encode_webp_rgba8, render_nodes_raster_bytes, render_page_raster_bytes_wgpu,
    render_scene_pdf_bytes_with_wgpu, ExportError, KrillaPdfOptions, OffscreenSceneRasterizer,
    RasterFormat, WebpMode, WgpuRasterizerError, WgpuSceneRasterizer, MAX_RASTER_SIDE_PX,
    MAX_RASTER_TOTAL_PX,
};

fn solid_rect(id: &str, x: f32, y: f32, w: f32, h: f32, color: Color) -> SceneNode {
    let mut node = SceneNode::leaf(id, NodeKind::Rect);
    node.bounds = Rect::xywh(x, y, w, h);
    node.fill = Some(color);
    node
}

fn gradient_card(id: &str, x: f32, y: f32, w: f32, h: f32, radius: f32) -> SceneNode {
    let mut node = SceneNode::leaf(id, NodeKind::Rect);
    node.bounds = Rect::xywh(x, y, w, h);
    node.corner_radius = radius;
    node.fill_type = SceneFillType::LinearGradient;
    node.gradient = Some(SceneGradient::Linear {
        angle_deg: 135.0,
        opacity: 1.0,
        stops: vec![
            SceneGradientStop {
                offset: 0.0,
                color: Color {
                    r: 0.14,
                    g: 0.36,
                    b: 0.88,
                    a: 1.0,
                },
            },
            SceneGradientStop {
                offset: 1.0,
                color: Color {
                    r: 0.52,
                    g: 0.18,
                    b: 0.78,
                    a: 1.0,
                },
            },
        ],
    });
    node.stroke = Some(SceneStroke {
        color: Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 0.35,
        },
        width: 2.0,
        align: SceneStrokeAlign::Inside,
        sides: None,
    });
    node
}

fn rich_dashboard_page(id: &str, width: f32, height: f32) -> ScenePage {
    let mut children = Vec::new();

    // Header label (topmost)
    let mut title = SceneNode::leaf("title", NodeKind::Text);
    title.bounds = Rect::xywh(width * 0.05, height * 0.04, width * 0.6, height * 0.08);
    title.text = Some("OpenPencil Pure-Rust WGPU Export Benchmark".into());
    title.font_size = (height * 0.032).clamp(18.0, 96.0);
    title.fill = Some(Color::WHITE);
    children.push(title);

    // SVG vector chart ribbon
    let mut ribbon = SceneNode::leaf("ribbon", NodeKind::Path);
    ribbon.bounds = Rect::xywh(width * 0.05, height * 0.68, width * 0.9, height * 0.22);
    ribbon.svg_path = Some("M 0,180 C 180,20 340,220 540,80 S 880,190 1000,40".into());
    ribbon.stroke = Some(SceneStroke {
        color: Color {
            r: 0.25,
            g: 0.92,
            b: 0.62,
            a: 1.0,
        },
        width: 6.0,
        align: SceneStrokeAlign::Center,
        sides: None,
    });
    children.push(ribbon);

    // 4-card grid with rounded corners, gradients, and drop shadow on card 0
    let pad = width * 0.05;
    let gap = width * 0.03;
    let card_w = (width - pad * 2.0 - gap * 3.0) / 4.0;
    let card_h = height * 0.42;
    let card_y = height * 0.18;
    for i in 0..4 {
        let mut card = gradient_card(
            &format!("card-{i}"),
            pad + (card_w + gap) * i as f32,
            card_y,
            card_w,
            card_h,
            20.0,
        );
        if i == 0 {
            card.effects.push(Effect::DropShadow(DropShadow {
                offset_x: 0.0,
                offset_y: 8.0,
                blur: 18.0,
                color: Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.35,
                },
                inner: false,
            }));
        }
        children.push(card);
    }

    // Accent badge ellipse
    let mut orb = SceneNode::leaf("orb", NodeKind::Ellipse);
    orb.bounds = Rect::xywh(width * 0.84, height * 0.04, width * 0.08, width * 0.08);
    orb.fill = Some(Color {
        r: 0.98,
        g: 0.56,
        b: 0.14,
        a: 1.0,
    });
    children.push(orb);

    // Background plate (bottommost, because scene children are topmost-first)
    let bg = solid_rect(
        "backdrop",
        0.0,
        0.0,
        width,
        height,
        Color {
            r: 0.08,
            g: 0.10,
            b: 0.16,
            a: 1.0,
        },
    );
    children.push(bg);

    ScenePage {
        id: id.into(),
        name: format!("Page {id}"),
        children,
    }
}

fn pdf_slide_page(index: usize) -> ScenePage {
    let w = 960.0;
    let h = 540.0;
    let mut children = Vec::new();

    // Selectable vector text
    let mut heading = SceneNode::leaf(format!("slide-{index}-title"), NodeKind::Text);
    heading.bounds = Rect::xywh(48.0, 36.0, 620.0, 44.0);
    heading.text = Some(format!("Slide {:02} — Pure-Rust Vector PDF", index + 1));
    heading.font_size = 24.0;
    heading.fill = Some(Color::BLACK);
    children.push(heading);

    // Native vector gradient card
    children.push(gradient_card(
        &format!("slide-{index}-vector-card"),
        48.0,
        112.0,
        360.0,
        180.0,
        16.0,
    ));

    // Native SVG vector wave
    let mut wave = SceneNode::leaf(format!("slide-{index}-wave"), NodeKind::Path);
    wave.bounds = Rect::xywh(48.0, 324.0, 864.0, 140.0);
    wave.svg_path = Some("M 0,100 Q 216,10 432,80 T 864,40".into());
    wave.stroke = Some(SceneStroke {
        color: Color {
            r: 0.12,
            g: 0.52,
            b: 0.85,
            a: 1.0,
        },
        width: 4.0,
        align: SceneStrokeAlign::Center,
        sides: None,
    });
    children.push(wave);

    // Rotate through all 4 non-vector local-raster fallback kinds across the 10
    // pages, varying color per page so each slide emits a distinct @2x XObject.
    let tint = (index as f32) * 0.07;
    let effect_node = match index % 4 {
        0 => {
            let mut shader = SceneNode::leaf(format!("slide-{index}-shader"), NodeKind::Rect);
            shader.bounds = Rect::xywh(460.0, 112.0, 200.0, 140.0);
            shader.fill_type = SceneFillType::Shader;
            shader.shader = Some(SceneShader {
                sample_time: None,
                sksl: String::new(),
                uniforms: Vec::new(),
                opacity: 1.0,
                fallback: Color {
                    r: (0.28 + tint).min(1.0),
                    g: (0.22 + tint * 0.5).min(1.0),
                    b: (0.84 - tint * 0.4).max(0.1),
                    a: 1.0,
                },
            });
            shader
        }
        1 => {
            let mut mesh = SceneNode::leaf(format!("slide-{index}-mesh"), NodeKind::Rect);
            mesh.bounds = Rect::xywh(460.0, 112.0, 200.0, 140.0);
            mesh.fill_type = SceneFillType::MeshGradient;
            mesh.gradient = Some(SceneGradient::Mesh {
                rows: 2,
                cols: 2,
                colors: vec![
                    Color {
                        r: (0.92 - tint * 0.3).max(0.1),
                        g: (0.24 + tint).min(1.0),
                        b: 0.36,
                        a: 1.0,
                    },
                    Color {
                        r: 0.22,
                        g: 0.38,
                        b: (0.92 - tint * 0.3).max(0.1),
                        a: 1.0,
                    },
                    Color {
                        r: 0.14,
                        g: 0.78,
                        b: 0.48,
                        a: 1.0,
                    },
                    Color {
                        r: 0.96,
                        g: 0.82,
                        b: 0.18,
                        a: 1.0,
                    },
                ],
                opacity: 1.0,
            });
            mesh
        }
        2 => {
            let mut blurred = solid_rect(
                &format!("slide-{index}-blur"),
                460.0,
                112.0,
                200.0,
                140.0,
                Color {
                    r: (0.18 + tint).min(1.0),
                    g: 0.64,
                    b: (0.88 - tint * 0.3).max(0.1),
                    a: 0.9,
                },
            );
            blurred
                .effects
                .push(Effect::Blur(BlurEffect { radius: 8.0 }));
            blurred
        }
        _ => {
            let mut shadowed = solid_rect(
                &format!("slide-{index}-shadow"),
                460.0,
                112.0,
                200.0,
                140.0,
                Color {
                    r: (0.96 - tint * 0.2).max(0.2),
                    g: (0.94 - tint * 0.15).max(0.2),
                    b: 0.99,
                    a: 1.0,
                },
            );
            shadowed.corner_radius = 12.0;
            shadowed.effects.push(Effect::DropShadow(DropShadow {
                offset_x: 0.0,
                offset_y: 6.0,
                blur: 12.0,
                color: Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.3,
                },
                inner: false,
            }));
            shadowed
        }
    };
    children.push(effect_node);

    // White slide canvas background
    children.push(solid_rect(
        &format!("slide-{index}-bg"),
        0.0,
        0.0,
        w,
        h,
        Color::WHITE,
    ));

    ScenePage {
        id: format!("slide-{index}"),
        name: format!("Slide {}", index + 1),
        children,
    }
}

fn decode_png_rgba(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("read PNG header");
    let mut buf = vec![0u8; reader.output_buffer_size().expect("PNG buffer size")];
    let info = reader.next_frame(&mut buf).expect("decode PNG pixels");
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

fn psnr_and_mae_rgba(reference: &[u8], candidate: &[u8]) -> (f64, f64) {
    assert_eq!(reference.len(), candidate.len());
    let mut sum_sq = 0.0_f64;
    let mut sum_abs = 0.0_f64;
    for (&a, &b) in reference.iter().zip(candidate.iter()) {
        let diff = f64::from(a) - f64::from(b);
        sum_sq += diff * diff;
        sum_abs += diff.abs();
    }
    let count = reference.len() as f64;
    let mse = sum_sq / count;
    let mae = sum_abs / count;
    let psnr = if mse <= 1e-12 {
        f64::INFINITY
    } else {
        10.0 * ((255.0_f64 * 255.0_f64) / mse).log10()
    };
    (psnr, mae)
}

#[test]
fn bench_and_verify_1920x1080_png_export() {
    let _wgpu = EXPORT_PERF_WGPU_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut rasterizer =
        WgpuSceneRasterizer::new_headless().expect("headless wgpu rasterizer initializes");
    let page = rich_dashboard_page("bench-1080p", 1920.0, 1080.0);

    // Warm up pipeline cache before timing steady-state export.
    let _ = render_page_raster_bytes_wgpu(&mut rasterizer, &page, RasterFormat::Png, 1.0)
        .expect("warmup 1080p PNG");

    let start = Instant::now();
    let bytes = render_page_raster_bytes_wgpu(&mut rasterizer, &page, RasterFormat::Png, 1.0)
        .expect("1920x1080 PNG export");
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let (w, h, rgba) = decode_png_rgba(&bytes);
    assert_eq!((w, h), (1920, 1080));
    let opaque = rgba.chunks_exact(4).filter(|p| p[3] == 255).count();
    assert_eq!(opaque, 1920 * 1080, "backdrop fills full 1080p frame");

    // Sample backdrop pixel (10, 10) -> dark slate blue ~(20, 26, 41, 255).
    let idx = (10 * 1920 + 10) * 4;
    assert!(
        rgba[idx] < 45 && rgba[idx + 1] < 50 && rgba[idx + 2] > 25 && rgba[idx + 3] == 255,
        "unexpected backdrop pixel: {:?}",
        &rgba[idx..idx + 4]
    );
    eprintln!(
        "[bench/png-1080p] 1920x1080 elapsed_ms={elapsed_ms:.2} bytes={}",
        bytes.len()
    );
}

#[test]
fn bench_and_verify_4096x4096_png_export() {
    let _wgpu = EXPORT_PERF_WGPU_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut rasterizer =
        WgpuSceneRasterizer::new_headless().expect("headless wgpu rasterizer initializes");
    let page = rich_dashboard_page("bench-4k", 4096.0, 4096.0);

    let start = Instant::now();
    let bytes = render_page_raster_bytes_wgpu(&mut rasterizer, &page, RasterFormat::Png, 1.0)
        .expect("4096x4096 PNG export");
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let (w, h, rgba) = decode_png_rgba(&bytes);
    assert_eq!((w, h), (4096, 4096));
    assert_eq!(rgba.len(), 4096 * 4096 * 4);
    let idx = (20 * 4096 + 20) * 4;
    assert_eq!(rgba[idx + 3], 255);
    eprintln!(
        "[bench/png-4k] 4096x4096 elapsed_ms={elapsed_ms:.2} bytes={}",
        bytes.len()
    );
}

#[test]
fn bench_and_verify_10_page_krilla_pdf_with_2x_wgpu_fallbacks() {
    let _wgpu = EXPORT_PERF_WGPU_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut rasterizer =
        WgpuSceneRasterizer::new_headless().expect("headless wgpu rasterizer initializes");
    let scene = LayoutScene {
        pages: (0..10).map(pdf_slide_page).collect(),
        active_page_index: 0,
    };

    let mut opts = KrillaPdfOptions::default();
    opts.serialize_settings.pretty = true;

    let start = Instant::now();
    let pdf_bytes = render_scene_pdf_bytes_with_wgpu(&mut rasterizer, &scene, &mut opts)
        .expect("10-page krilla PDF with @2x wgpu fallbacks");
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

    assert_eq!(&pdf_bytes[..5], b"%PDF-");
    assert!(pdf_bytes[pdf_bytes.len().saturating_sub(16)..]
        .windows(5)
        .any(|w| w == b"%%EOF"));

    let text = String::from_utf8_lossy(&pdf_bytes);
    let page_count = text
        .match_indices("/Type /Page")
        .filter(|(idx, _)| !text[*idx + "/Type /Page".len()..].starts_with('s'))
        .count();
    let image_xobjects = text.matches("/Subtype /Image").count();
    assert_eq!(page_count, 10, "expected exact 10 PDF pages");
    assert!(
        image_xobjects >= 10,
        "expected >= 10 embedded @2x wgpu fallback Image XObjects, got {image_xobjects}"
    );
    eprintln!(
        "[bench/pdf-10page] pages={page_count} xobjects={image_xobjects} elapsed_ms={elapsed_ms:.2} bytes={}",
        pdf_bytes.len()
    );
}

#[test]
fn bench_and_verify_webp_lossless_fidelity() {
    let _wgpu = EXPORT_PERF_WGPU_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut rasterizer =
        WgpuSceneRasterizer::new_headless().expect("headless wgpu rasterizer initializes");
    let page = rich_dashboard_page("bench-webp", 1280.0, 720.0);
    let bounds = op_render_export::page_bounds(&page).expect("page bounds");
    let source = rasterizer
        .render_nodes_rgba8(&page.children, bounds, 1.0, true)
        .expect("render 1280x720 RGBA8 frame");
    assert_eq!((source.width, source.height), (1280, 720));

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

    let lossy_start = Instant::now();
    let lossy_bytes = encode_webp_rgba8(
        &source.pixels,
        source.width,
        source.height,
        WebpMode::Lossy { quality: 92.0 },
    )
    .expect("image-webp encode");
    let lossy_ms = lossy_start.elapsed().as_secs_f64() * 1000.0;

    assert_eq!(&lossy_bytes[0..4], b"RIFF");
    assert_eq!(&lossy_bytes[8..12], b"WEBP");
    let (lossy_rgba, lw, lh) = decode_webp_rgba(&lossy_bytes);
    assert_eq!((lw, lh), (1280, 720));
    let (psnr_db, mae) = psnr_and_mae_rgba(&source.pixels, &lossy_rgba);
    assert!(
        psnr_db >= 34.0 && mae <= 4.0,
        "WebP fidelity below floor: psnr={psnr_db:.2} dB, mae={mae:.2}"
    );

    let lossless_start = Instant::now();
    let lossless_bytes = encode_webp_rgba8(
        &source.pixels,
        source.width,
        source.height,
        WebpMode::Lossless,
    )
    .expect("image-webp VP8L lossless encode");
    let lossless_ms = lossless_start.elapsed().as_secs_f64() * 1000.0;

    assert_eq!(&lossless_bytes[0..4], b"RIFF");
    assert_eq!(&lossless_bytes[8..12], b"WEBP");
    assert_eq!(&lossless_bytes[12..16], b"VP8L");
    let (lossless_rgba, llw, llh) = decode_webp_rgba(&lossless_bytes);
    assert_eq!((llw, llh), (1280, 720));
    assert_eq!(
        lossless_rgba, source.pixels,
        "VP8L lossless WebP must round-trip RGBA8 bit-for-bit"
    );

    eprintln!(
        "[bench/webp-default] 1280x720 elapsed_ms={lossy_ms:.2} bytes={} psnr_db={psnr_db:.2} mae={mae:.3}",
        lossy_bytes.len()
    );
    eprintln!(
        "[bench/webp-lossless] 1280x720 elapsed_ms={lossless_ms:.2} bytes={} bit_exact=true",
        lossless_bytes.len()
    );
}

#[test]
fn enforce_16384_px_and_64_mpx_oom_limits_on_all_export_paths() {
    let _wgpu = EXPORT_PERF_WGPU_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    assert_eq!(MAX_RASTER_SIDE_PX, 16_384);
    assert_eq!(MAX_RASTER_TOTAL_PX, 64_000_000);

    // 1. Per-side cap exceeded on width (16385 x 1) and height (1 x 16385).
    for (w, h) in [(16_385.0, 1.0), (1.0, 16_385.0)] {
        let err =
            render_nodes_raster_bytes(Rect::xywh(0.0, 0.0, w, h), &[], RasterFormat::Png, 1.0, 0.0)
                .unwrap_err();
        assert!(
            matches!(err, ExportError::OutputTooLarge { .. }),
            "expected OutputTooLarge for {w}x{h}, got {err:?}"
        );
    }

    // 2. Total-pixel cap exceeded while each side stays <= 16,384 px.
    for (w, h, scale) in [
        (16_384.0, 4_000.0, 1.0), // 65.5 MPx
        (8_001.0, 8_001.0, 1.0),  // 64.016 MPx
        (4_096.0, 4_096.0, 2.0),  // 8192 x 8192 = 67.1 MPx at @2x
    ] {
        let err = render_nodes_raster_bytes(
            Rect::xywh(0.0, 0.0, w, h),
            &[],
            RasterFormat::Png,
            scale,
            0.0,
        )
        .unwrap_err();
        assert!(
            matches!(err, ExportError::OutputTooLarge { .. }),
            "expected OutputTooLarge for {w}x{h}@{scale}x, got {err:?}"
        );
    }

    // 3. Direct WgpuSceneRasterizer also enforces the exact same cap + invalid bounds.
    let mut rasterizer =
        WgpuSceneRasterizer::new_headless().expect("headless wgpu rasterizer initializes");
    assert!(matches!(
        rasterizer.render_nodes_rgba8(&[], Rect::xywh(0.0, 0.0, 4_096.0, 4_096.0), 2.0, true),
        Err(WgpuRasterizerError::OutputTooLarge {
            width_px: 8_192,
            height_px: 8_192
        })
    ));
    for bad in [
        Rect::xywh(0.0, 0.0, 0.0, 100.0),
        Rect::xywh(0.0, 0.0, -10.0, 100.0),
        Rect::xywh(f32::NAN, 0.0, 100.0, 100.0),
        Rect::xywh(0.0, 0.0, f32::INFINITY, 100.0),
    ] {
        assert!(
            matches!(
                rasterizer.render_nodes_rgba8(&[], bad, 1.0, true),
                Err(WgpuRasterizerError::InvalidBounds { .. })
            ),
            "expected InvalidBounds for {bad:?}"
        );
    }
}

use super::*;
use crate::raster_encode::encode_png_rgba8;
use crate::test_support::{filled_rect, scene_with};
use base64::Engine as _;
use op_editor_ui::layout_scene::{
    BlurEffect, DropShadow, Effect, LayoutScene, NodeKind, SceneFillType, SceneGradient,
    SceneGradientStop, SceneNode, ScenePage, SceneShader, SceneStroke, SceneStrokeAlign,
    SceneTextRun,
};
use op_editor_ui::{Color, ImageBlendMode, Rect};

fn uncompressed_options<'a>() -> KrillaPdfOptions<'a> {
    let mut opts = KrillaPdfOptions::default();
    opts.serialize_settings.compress_content_streams = false;
    opts.serialize_settings.pretty = true;
    opts
}

fn count_pdf_pages(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    text.matches("/Type /Page\n").count()
        + text.matches("/Type /Page ").count()
        + text.matches("/Type /Page\r").count()
}

fn assert_valid_pdf_envelope(bytes: &[u8]) {
    assert!(bytes.len() > 32, "PDF too short: {} bytes", bytes.len());
    assert_eq!(&bytes[..5], b"%PDF-", "missing %PDF- header");
    let tail = &bytes[bytes.len().saturating_sub(16)..];
    assert!(
        tail.windows(5).any(|w| w == b"%%EOF"),
        "missing %%EOF trailer"
    );
}

#[test]
fn krilla_pdf_emits_real_vector_ops_for_shapes_and_svg_paths() {
    let mut rounded = filled_rect(
        "rounded",
        0.0,
        0.0,
        120.0,
        60.0,
        Color {
            r: 0.2,
            g: 0.4,
            b: 0.9,
            a: 1.0,
        },
    );
    rounded.corner_radii = Some([12.0, 4.0, 12.0, 4.0]);
    rounded.stroke = Some(SceneStroke {
        color: Color::BLACK,
        width: 2.0,
        sides: None,
        align: SceneStrokeAlign::Inside,
    });

    let mut oval = SceneNode::leaf("oval", NodeKind::Ellipse);
    oval.bounds = Rect::xywh(140.0, 0.0, 60.0, 40.0);
    oval.fill = Some(Color {
        r: 0.9,
        g: 0.3,
        b: 0.2,
        a: 1.0,
    });

    let mut poly = SceneNode::leaf("poly", NodeKind::Polygon);
    poly.bounds = Rect::xywh(220.0, 0.0, 50.0, 50.0);
    poly.polygon_sides = 6;
    poly.fill = Some(Color {
        r: 0.1,
        g: 0.7,
        b: 0.3,
        a: 1.0,
    });

    // Compound SVG path with EvenOdd fill rule (nested square cutout).
    let mut svg_path = SceneNode::leaf("donut-path", NodeKind::Path);
    svg_path.bounds = Rect::xywh(0.0, 80.0, 80.0, 80.0);
    svg_path.svg_path = Some("M0 0 H80 V80 H0 Z M20 20 H60 V60 H20 Z".into());
    svg_path.even_odd_fill = true;
    svg_path.fill = Some(Color {
        r: 0.4,
        g: 0.2,
        b: 0.8,
        a: 1.0,
    });

    let scene = scene_with(vec![rounded, oval, poly, svg_path]);
    let mut opts = uncompressed_options();
    let bytes = render_scene_pdf_bytes(&scene, &mut opts).expect("krilla vector PDF");
    assert_valid_pdf_envelope(&bytes);
    assert_eq!(count_pdf_pages(&bytes), 1);

    let pdf_text = String::from_utf8_lossy(&bytes);
    // Real vector PDF path operators: moveto (`m`), curveto (`c`), even-odd fill (`f*`), stroke (`S`).
    assert!(
        pdf_text.contains(" m\n") || pdf_text.contains(" m "),
        "expected vector moveto op"
    );
    assert!(
        pdf_text.contains(" c\n") || pdf_text.contains(" c "),
        "expected cubic Bezier op"
    );
    assert!(
        pdf_text.contains("f*") || pdf_text.contains("B*"),
        "expected even-odd fill operator"
    );
    assert!(
        pdf_text.contains(" S\n") || pdf_text.contains("\nS\n") || pdf_text.contains(" B\n"),
        "expected vector stroke operator"
    );
}

#[test]
fn krilla_pdf_renders_linear_and_radial_gradients_blend_modes_opacity_and_clips() {
    let mut lin = SceneNode::leaf("lin-grad", NodeKind::Rect);
    lin.bounds = Rect::xywh(0.0, 0.0, 100.0, 60.0);
    lin.fill_type = SceneFillType::LinearGradient;
    lin.gradient = Some(SceneGradient::Linear {
        angle_deg: 90.0,
        opacity: 1.0,
        stops: vec![
            SceneGradientStop {
                offset: 0.0,
                color: Color {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            },
            SceneGradientStop {
                offset: 1.0,
                color: Color {
                    r: 0.0,
                    g: 0.0,
                    b: 1.0,
                    a: 1.0,
                },
            },
        ],
    });

    let mut rad = SceneNode::leaf("rad-grad", NodeKind::Ellipse);
    rad.bounds = Rect::xywh(120.0, 0.0, 80.0, 80.0);
    rad.fill_type = SceneFillType::RadialGradient;
    rad.blend_mode = ImageBlendMode::Multiply;
    rad.composite_opacity = 0.75;
    rad.gradient = Some(SceneGradient::Radial {
        cx: 0.5,
        cy: 0.5,
        radius: 0.5,
        opacity: 1.0,
        stops: vec![
            SceneGradientStop {
                offset: 0.0,
                color: Color::WHITE,
            },
            SceneGradientStop {
                offset: 1.0,
                color: Color::BLACK,
            },
        ],
    });

    let mut clip_frame = SceneNode::leaf("clip-frame", NodeKind::Frame);
    clip_frame.bounds = Rect::xywh(0.0, 90.0, 100.0, 50.0);
    clip_frame.corner_radius = 8.0;
    clip_frame.clip_content = true;
    clip_frame.children = vec![filled_rect(
        "overflow",
        0.0,
        90.0,
        200.0,
        100.0,
        Color::BLACK,
    )];

    let scene = scene_with(vec![lin, rad, clip_frame]);
    let mut opts = uncompressed_options();
    let bytes = render_scene_pdf_bytes(&scene, &mut opts).expect("gradients + clip PDF");
    assert_valid_pdf_envelope(&bytes);

    let pdf_text = String::from_utf8_lossy(&bytes);
    assert!(
        pdf_text.contains("/ShadingType 2"),
        "expected PDF axial (linear) shading"
    );
    assert!(
        pdf_text.contains("/ShadingType 3"),
        "expected PDF radial shading"
    );
    assert!(
        pdf_text.contains("/BM /Multiply"),
        "expected Multiply PDF blend mode"
    );
    assert!(
        pdf_text.contains("W n") || pdf_text.contains("W\nn"),
        "expected vector clip path operator"
    );
}

#[test]
fn krilla_pdf_embeds_vector_text_runs_and_bitmap_images() {
    // Pure-Rust PNG fixture (no Skia needed).
    let rgba = vec![
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
    ];
    let png_bytes = encode_png_rgba8(&rgba, 2, 2).expect("fixture PNG");
    let data_url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png_bytes)
    );

    let mut img = SceneNode::leaf("photo", NodeKind::Rect);
    img.bounds = Rect::xywh(0.0, 0.0, 48.0, 48.0);
    img.corner_radius = 6.0;
    img.image_src = Some(data_url.into());

    let mut text = SceneNode::leaf("headline", NodeKind::Text);
    text.bounds = Rect::xywh(60.0, 0.0, 200.0, 40.0);
    text.text = Some("Hello Vector PDF".into());
    text.font_size = 18.0;
    text.fill = Some(Color::BLACK);
    text.text_runs = vec![SceneTextRun {
        start: 6,
        end: 12,
        font_size: 20.0,
        font_weight: 700,
        fill: Some(Color {
            r: 0.1,
            g: 0.3,
            b: 0.9,
            a: 1.0,
        }),
        italic: false,
        underline: true,
        strikethrough: false,
    }];

    let scene = scene_with(vec![img, text]);
    let mut opts = uncompressed_options();
    let bytes = render_scene_pdf_bytes(&scene, &mut opts).expect("text + image PDF");
    assert_valid_pdf_envelope(&bytes);

    let pdf_text = String::from_utf8_lossy(&bytes);
    assert!(
        pdf_text.contains("/Subtype /Image"),
        "expected embedded image XObject"
    );
    assert!(
        pdf_text.contains("BT\n") || pdf_text.contains("BT "),
        "expected native PDF text object (BT/ET)"
    );
    assert!(
        pdf_text.contains("/Type /Font"),
        "expected subsetted embedded font resource"
    );
}

#[test]
fn krilla_pdf_supports_multi_page_and_skips_empty_pages() {
    let scene = LayoutScene {
        pages: vec![
            ScenePage {
                id: "p1".into(),
                name: "Page 1".into(),
                children: vec![filled_rect("r1", 0.0, 0.0, 100.0, 60.0, Color::BLACK)],
            },
            ScenePage {
                id: "empty".into(),
                name: "Empty".into(),
                children: Vec::new(),
            },
            ScenePage {
                id: "p2".into(),
                name: "Page 2".into(),
                children: vec![filled_rect("r2", 20.0, 30.0, 180.0, 90.0, Color::WHITE)],
            },
        ],
        active_page_index: 0,
    };
    let mut opts = uncompressed_options();
    let bytes = render_scene_pdf_bytes(&scene, &mut opts).expect("multi-page PDF");
    assert_valid_pdf_envelope(&bytes);
    assert_eq!(
        count_pdf_pages(&bytes),
        2,
        "empty page must be skipped, yielding 2 pages"
    );
}

#[test]
fn krilla_pdf_invokes_local_raster_callback_at_2x_for_non_vector_effects() {
    let mut shader_node = SceneNode::leaf("shader-box", NodeKind::Rect);
    shader_node.bounds = Rect::xywh(0.0, 0.0, 80.0, 60.0);
    shader_node.fill_type = SceneFillType::Shader;
    shader_node.shader = Some(SceneShader {
        sample_time: None,
        sksl: "half4 main(float2 p){ return half4(1.0); }".into(),
        uniforms: Vec::new(),
        opacity: 1.0,
        fallback: Color::BLACK,
    });

    let mut mesh_node = SceneNode::leaf("mesh-box", NodeKind::Rect);
    mesh_node.bounds = Rect::xywh(100.0, 0.0, 80.0, 60.0);
    mesh_node.fill_type = SceneFillType::MeshGradient;
    mesh_node.gradient = Some(SceneGradient::Mesh {
        rows: 2,
        cols: 2,
        colors: vec![Color::BLACK, Color::WHITE, Color::WHITE, Color::BLACK],
        opacity: 1.0,
    });

    let mut blur_node = filled_rect("blur-box", 0.0, 80.0, 60.0, 40.0, Color::BLACK);
    blur_node
        .effects
        .push(Effect::Blur(BlurEffect { radius: 8.0 }));

    let mut shadow_node = filled_rect("shadow-box", 80.0, 80.0, 60.0, 40.0, Color::BLACK);
    shadow_node.effects.push(Effect::DropShadow(DropShadow {
        offset_x: 0.0,
        offset_y: 4.0,
        blur: 12.0,
        color: Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.4,
        },
        inner: false,
    }));

    // Sibling vector text must remain native vector text (not rasterized).
    let mut sibling_text = SceneNode::leaf("vector-label", NodeKind::Text);
    sibling_text.bounds = Rect::xywh(0.0, 140.0, 160.0, 24.0);
    sibling_text.text = Some("Selectable Text".into());
    sibling_text.font_size = 14.0;
    sibling_text.fill = Some(Color::BLACK);

    let scene = scene_with(vec![
        shader_node,
        mesh_node,
        blur_node,
        shadow_node,
        sibling_text,
    ]);

    let mut captured: Vec<(String, f32)> = Vec::new();
    let mut callback =
        |node: &SceneNode, scale: f32| -> Result<Option<LocalRasterOutput>, LocalRasterError> {
            captured.push((node.id.clone(), scale));
            // Produce a small transparent PNG XObject at the requested scale.
            let rgba = vec![
                255, 64, 128, 200, 0, 128, 255, 128, 64, 255, 0, 255, 0, 0, 0, 0,
            ];
            let png_bytes = encode_png_rgba8(&rgba, 2, 2)?;
            Ok(Some(LocalRasterOutput {
                png_bytes,
                dest_bounds: node.bounds,
            }))
        };

    let mut opts = uncompressed_options();
    opts.local_raster = Some(&mut callback);
    let bytes = render_scene_pdf_bytes(&scene, &mut opts).expect("hybrid raster-fallback PDF");
    assert_valid_pdf_envelope(&bytes);

    assert_eq!(captured.len(), 4, "expected 4 non-vector nodes rasterized");
    for (_, scale) in &captured {
        assert!((*scale - 2.0).abs() < f32::EPSILON, "expected @2x scale");
    }
    let ids: Vec<&str> = captured.iter().map(|(id, _)| id.as_str()).collect();
    assert!(ids.contains(&"shader-box"));
    assert!(ids.contains(&"mesh-box"));
    assert!(ids.contains(&"blur-box"));
    assert!(ids.contains(&"shadow-box"));
    assert!(!ids.contains(&"vector-label"));

    let pdf_text = String::from_utf8_lossy(&bytes);
    assert!(
        pdf_text.contains("/Subtype /Image"),
        "expected transparent PNG XObjects embedded"
    );
    assert!(
        pdf_text.contains("/SMask"),
        "expected alpha SMask on transparent PNG XObjects"
    );
    assert!(
        pdf_text.contains("BT\n") || pdf_text.contains("BT "),
        "sibling text must stay selectable vector text"
    );
}

#[test]
fn krilla_pdf_propagates_typed_local_raster_error() {
    let mut blur_node = filled_rect("broken-blur", 0.0, 0.0, 40.0, 40.0, Color::BLACK);
    blur_node
        .effects
        .push(Effect::Blur(BlurEffect { radius: 6.0 }));
    let scene = scene_with(vec![blur_node]);

    let mut callback =
        |_node: &SceneNode, _scale: f32| -> Result<Option<LocalRasterOutput>, LocalRasterError> {
            Err(LocalRasterError::SurfaceAllocation {
                width_px: 80,
                height_px: 80,
            })
        };
    let mut opts = uncompressed_options();
    opts.local_raster = Some(&mut callback);
    let err = render_scene_pdf_bytes(&scene, &mut opts).expect_err("typed error must propagate");
    assert_eq!(
        err,
        KrillaPdfError::RasterFallbackFailed {
            node_id: "broken-blur".into(),
            source: LocalRasterError::SurfaceAllocation {
                width_px: 80,
                height_px: 80,
            },
        }
    );
}

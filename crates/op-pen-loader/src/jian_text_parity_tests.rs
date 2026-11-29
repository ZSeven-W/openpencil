//! Frozen-baseline parity tests verifying pure-Rust [`JianTextMeasure`]
//! against the reference `SkiaMeasure` metrics captured during Wave 3b
//! dual-run verification before `jian-skia` decommissioning.
//!
//! Runs whenever `jian-text-measure` (the default feature) is enabled, with
//! zero Skia dependencies.

use std::collections::BTreeMap;
use std::rc::Rc;

use jian_core::layout::measure::{FontStyleKind, MeasureBackend, MeasureRequest, StyledRun};

use crate::jian_text_measure::JianTextMeasure;
use crate::{load_canonical, pen_document_to_payload_with_measure, NodePayload};

struct TextParityCase {
    label: &'static str,
    text: &'static str,
    font_family: Option<&'static str>,
    font_size: f32,
    font_weight: u16,
    font_style: FontStyleKind,
    letter_spacing: f32,
    line_height: f32,
    max_width: Option<f32>,
    /// Frozen Wave 3b `SkiaMeasure` reference `(width, height, line_count)`.
    skia_ref_width: f32,
    skia_ref_height: f32,
    skia_ref_lines: u16,
}

fn relative_drift_pct(reference: f32, candidate: f32) -> f32 {
    if reference.abs() < 1e-3 {
        if candidate.abs() < 1e-3 {
            0.0
        } else {
            100.0
        }
    } else {
        ((candidate - reference).abs() / reference.abs()) * 100.0
    }
}

fn within_budget(reference: f32, candidate: f32, max_pct: f32, min_abs_px: f32) -> bool {
    let abs_diff = (candidate - reference).abs();
    let pct = relative_drift_pct(reference, candidate);
    abs_diff <= min_abs_px || pct <= max_pct
}

fn collect_node_rects(nodes: &[NodePayload], out: &mut BTreeMap<String, [f32; 4]>) {
    for node in nodes {
        out.insert(node.schema_id.clone(), [node.x, node.y, node.w, node.h]);
        collect_node_rects(&node.children, out);
    }
}

#[test]
fn jian_text_matches_frozen_skia_baseline_across_openpencil_text_runs() {
    let jian_text = JianTextMeasure::new();

    // Reference metrics captured directly from `jian_skia::SkiaMeasure` in Wave 3b
    // (mean width drift 0.03%, max 0.26%, 2/2 wrapped line match).
    let cases = [
        TextParityCase {
            label: "latin_headline_bold",
            text: "Welcome Back",
            font_family: None,
            font_size: 28.0,
            font_weight: 700,
            font_style: FontStyleKind::Normal,
            letter_spacing: 0.0,
            line_height: 0.0,
            max_width: None,
            skia_ref_width: 192.32,
            skia_ref_height: 28.00,
            skia_ref_lines: 1,
        },
        TextParityCase {
            label: "latin_nav_semibold_tracked",
            text: "Focus Protocol",
            font_family: None,
            font_size: 16.0,
            font_weight: 600,
            font_style: FontStyleKind::Normal,
            letter_spacing: 1.2,
            line_height: 1.4,
            max_width: None,
            skia_ref_width: 126.71,
            skia_ref_height: 22.40,
            skia_ref_lines: 1,
        },
        TextParityCase {
            label: "latin_italic_caption",
            text: "Design tokens synced automatically",
            font_family: None,
            font_size: 13.0,
            font_weight: 400,
            font_style: FontStyleKind::Italic,
            letter_spacing: 0.0,
            line_height: 1.3,
            max_width: None,
            skia_ref_width: 206.66,
            skia_ref_height: 16.90,
            skia_ref_lines: 1,
        },
        TextParityCase {
            label: "latin_multiline_explicit",
            text: "Line one headline\nLine two detail\nLine three footer",
            font_family: None,
            font_size: 15.0,
            font_weight: 400,
            font_style: FontStyleKind::Normal,
            letter_spacing: 0.0,
            line_height: 1.5,
            max_width: None,
            skia_ref_width: 118.44,
            skia_ref_height: 67.50,
            skia_ref_lines: 3,
        },
        TextParityCase {
            label: "latin_wrapped_paragraph",
            text: "OpenPencil builds canonical vector scenes with deterministic flex layout and live preview reflow.",
            font_family: None,
            font_size: 14.0,
            font_weight: 400,
            font_style: FontStyleKind::Normal,
            letter_spacing: 0.0,
            line_height: 1.4,
            max_width: Some(220.0),
            skia_ref_width: 217.90,
            skia_ref_height: 58.80,
            skia_ref_lines: 3,
        },
        TextParityCase {
            label: "cjk_short_eta",
            text: "预计12分钟",
            font_family: None,
            font_size: 13.0,
            font_weight: 400,
            font_style: FontStyleKind::Normal,
            letter_spacing: 0.0,
            line_height: 0.0,
            max_width: None,
            skia_ref_width: 66.46,
            skia_ref_height: 18.00,
            skia_ref_lines: 1,
        },
        TextParityCase {
            label: "cjk_nav_status_wrapped",
            text: "导航已结束，可随时恢复导航",
            font_family: None,
            font_size: 13.0,
            font_weight: 400,
            font_style: FontStyleKind::Normal,
            letter_spacing: 0.0,
            line_height: 1.35,
            max_width: Some(80.0),
            skia_ref_width: 78.00,
            skia_ref_height: 52.65,
            skia_ref_lines: 3,
        },
        TextParityCase {
            label: "mixed_cjk_latin_card_title",
            text: "OpenPencil 设计系统 v1.1",
            font_family: None,
            font_size: 18.0,
            font_weight: 500,
            font_style: FontStyleKind::Normal,
            letter_spacing: 0.0,
            line_height: 1.25,
            max_width: None,
            skia_ref_width: 209.08,
            skia_ref_height: 22.50,
            skia_ref_lines: 1,
        },
    ];

    for case in &cases {
        let runs = [StyledRun {
            text: case.text,
            font_family: case.font_family,
            font_size: case.font_size,
            font_weight: case.font_weight,
            font_style: case.font_style,
            letter_spacing: case.letter_spacing,
        }];
        let req = MeasureRequest {
            runs: &runs,
            line_height: case.line_height,
            max_width: case.max_width,
        };
        let jt_res = jian_text.measure(&req);

        assert_eq!(
            case.skia_ref_lines, jt_res.line_count,
            "{}: wrapped/explicit line count mismatch vs frozen Skia baseline (ref={}, jian-text={jt_res:?})",
            case.label, case.skia_ref_lines
        );
        assert!(
            within_budget(case.skia_ref_width, jt_res.width, 6.0, 2.0),
            "{}: width drift too large vs frozen Skia baseline (ref={:.2}, jian-text={:.2}, {:.2}%)",
            case.label,
            case.skia_ref_width,
            jt_res.width,
            relative_drift_pct(case.skia_ref_width, jt_res.width),
        );
        assert!(
            within_budget(case.skia_ref_height, jt_res.height, 8.0, 2.0),
            "{}: height drift too large vs frozen Skia baseline (ref={:.2}, jian-text={:.2}, {:.2}%)",
            case.label,
            case.skia_ref_height,
            jt_res.height,
            relative_drift_pct(case.skia_ref_height, jt_res.height),
        );
    }
}

#[test]
fn jian_text_matches_frozen_skia_baseline_on_openpencil_op_document_layout() {
    let src = r##"{
      "version": "1.1",
      "pages": [{
        "id": "p1",
        "name": "Card",
        "children": [{
          "type": "frame",
          "id": "card",
          "x": 40,
          "y": 40,
          "width": 320,
          "height": "fit_content",
          "layout": "vertical",
          "padding": 16,
          "gap": 12,
          "children": [
            {
              "type": "text",
              "id": "title",
              "content": "Welcome Back",
              "fontSize": 24,
              "fontWeight": 700,
              "lineHeight": 1.3
            },
            {
              "type": "text",
              "id": "body",
              "width": 288,
              "height": "fit_content",
              "textGrowth": "fixed-width",
              "content": "OpenPencil lays out flex cards identically across Skia and pure-Rust typography backends.",
              "fontSize": 14,
              "lineHeight": 1.4
            },
            {
              "type": "frame",
              "id": "badge-row",
              "width": "fit_content",
              "height": "fit_content",
              "layout": "horizontal",
              "gap": 8,
              "children": [
                {
                  "type": "text",
                  "id": "badge-en",
                  "content": "Ready",
                  "fontSize": 12,
                  "fontWeight": 600,
                  "lineHeight": 1.2
                },
                {
                  "type": "text",
                  "id": "badge-cjk",
                  "content": "预计12分钟",
                  "fontSize": 12,
                  "lineHeight": 1.2
                }
              ]
            }
          ]
        }]
      }],
      "children": []
    }"##;

    // Frozen Wave 3b `SkiaMeasure` node layout rects `[x, y, w, h]`.
    let skia_baseline: [(&str, [f32; 4]); 6] = [
        ("card", [40.0, 40.0, 320.0, 160.0]),
        ("title", [56.0, 56.0, 165.0, 31.0]),
        ("body", [56.0, 99.0, 288.0, 59.0]),
        ("badge-row", [56.0, 170.0, 105.0, 14.0]),
        ("badge-en", [56.0, 170.0, 36.0, 14.0]),
        ("badge-cjk", [100.0, 170.0, 61.0, 14.0]),
    ];

    let doc = load_canonical(src).expect("fixture parses").value;
    let jt_loaded = pen_document_to_payload_with_measure(&doc, Rc::new(JianTextMeasure::new()));

    let mut jt_rects = BTreeMap::new();
    collect_node_rects(&jt_loaded.payload.pages[0].children, &mut jt_rects);
    assert_eq!(skia_baseline.len(), jt_rects.len());

    for (id, s) in skia_baseline {
        let j = jt_rects.get(id).expect("matching node id");
        assert!(
            within_budget(s[2], j[2], 6.0, 2.0),
            "node {id} width drift too large vs frozen Skia baseline: ref={s:?}, jian-text={j:?}"
        );
        assert!(
            within_budget(s[3], j[3], 8.0, 2.0),
            "node {id} height drift too large vs frozen Skia baseline: ref={s:?}, jian-text={j:?}"
        );
    }
}

#[test]
fn jian_text_matches_frozen_skia_baseline_on_shipped_normal_scroll_op_fixture() {
    let fixture = include_str!("../fixtures/normal-scroll.op");
    let doc = load_canonical(fixture)
        .expect("normal-scroll.op parses")
        .value;

    // Frozen Wave 3b `SkiaMeasure` container rects (0.00% drift across all 7 nodes).
    let expected_containers: [(&str, [f32; 4]); 6] = [
        ("phone", [0.0, 0.0, 375.0, 812.0]),
        ("header", [0.0, 0.0, 375.0, 62.0]),
        ("body", [0.0, 62.0, 375.0, 650.0]),
        ("first", [0.0, 62.0, 375.0, 650.0]),
        ("last", [0.0, 712.0, 375.0, 400.0]),
        ("footer", [0.0, 712.0, 375.0, 100.0]),
    ];

    let jt_loaded = pen_document_to_payload_with_measure(&doc, Rc::new(JianTextMeasure::new()));
    let mut jt_rects = BTreeMap::new();
    for page in &jt_loaded.payload.pages {
        collect_node_rects(&page.children, &mut jt_rects);
    }
    assert_eq!(
        jt_rects.len(),
        7,
        "normal-scroll.op fixture must have 7 nodes"
    );

    for (id, expected) in expected_containers {
        let actual = jt_rects.get(id).expect("expected container node");
        assert_eq!(
            *actual, expected,
            "normal-scroll.op node {id} rect mismatch"
        );
    }
    let fee = jt_rects.get("fee").expect("fee text node");
    assert!(
        fee[2] > 20.0 && fee[2] < 60.0 && fee[3] >= 12.0 && fee[3] <= 30.0,
        "unexpected fee text rect: {fee:?}"
    );
}

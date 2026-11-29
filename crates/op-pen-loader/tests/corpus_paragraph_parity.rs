//! Full-corpus Skia Paragraph (`main@638fd3b65`, `jian-skia@b379d02`) vs
//! pure-Rust `JianTextMeasure` (`jian-text`) parity regression test (spec §3.1 / §6.1).
//!
//! Loads the repository's 17 git-tracked bundled `.ttf` fonts into a
//! deterministic `FontSystem::bundled_only()` (`JianTextMeasure`) and compares
//! natural single-line width and wrapped paragraph line counts against the
//! frozen locked-font `SkiaMeasure` baseline across every git-tracked `.op`/`.pen`
//! corpus document in `openpencil/` and `vendor/jian/`.
//!
//! Set `CORPUS_BASELINE_PATH=/tmp/skia_corpus_baseline_full.json` to additionally
//! audit local untracked `.op`/`.pen` documents against the full snapshot.

#![cfg(feature = "jian-text-measure")]

use std::fs;
use std::path::{Path, PathBuf};

use jian_core::layout::measure::{FontStyleKind, MeasureBackend, MeasureRequest, StyledRun};
use jian_ops_schema::node::text::FontStyleKind as SchemaFontStyle;
use jian_ops_schema::node::{FontWeight as SchemaFontWeight, PenNode, TextContent, TextNode};
use jian_ops_schema::style::FontStyleKind as SegmentFontStyle;
use jian_text::FontSystem;
use op_pen_loader::JianTextMeasure;
use serde::Deserialize;

const BUNDLED_FAMILIES: &[&str] = &[
    "Archivo",
    "Cormorant Garamond",
    "DM Mono",
    "DM Sans",
    "DM Serif Display",
    "Instrument Serif",
    "Inter",
    "JetBrains Mono",
    "Libre Caslon Text",
    "Manrope",
    "Noto Sans SC",
    "Noto Serif SC",
    "Outfit",
    "Plus Jakarta Sans",
    "Roboto",
    "Space Grotesk",
];

const BUNDLED_FONT_REL_PATHS: &[&str] = &[
    "crates/op-host-desktop/assets/fonts/CormorantGaramond-VF.ttf",
    "crates/op-host-desktop/assets/fonts/DMMono-Medium.ttf",
    "crates/op-host-desktop/assets/fonts/DMMono-Regular.ttf",
    "crates/op-host-desktop/assets/fonts/DMSans-VF.ttf",
    "crates/op-host-desktop/assets/fonts/DMSerifDisplay-Regular.ttf",
    "crates/op-host-desktop/assets/fonts/InstrumentSerif-Regular.ttf",
    "crates/op-host-desktop/assets/fonts/Inter-VF.ttf",
    "crates/op-host-desktop/assets/fonts/JetBrainsMono-VF.ttf",
    "crates/op-host-desktop/assets/fonts/Manrope-VF.ttf",
    "crates/op-host-desktop/assets/fonts/Outfit-VF.ttf",
    "crates/op-host-desktop/assets/fonts/SpaceGrotesk-VF.ttf",
    "crates/op-host-native/assets/Roboto-Regular.ttf",
    "packaging/shared/fonts/Archivo-VF.ttf",
    "packaging/shared/fonts/LibreCaslonText-VF.ttf",
    "packaging/shared/fonts/NotoSansSC-VF.ttf",
    "packaging/shared/fonts/NotoSerifSC-VF.ttf",
    "packaging/shared/fonts/PlusJakartaSans-VF.ttf",
];

#[derive(Debug, Deserialize)]
struct BaselineFixture {
    skia_baseline_commit: String,
    parsed_unique_docs: usize,
    unique_text_nodes: usize,
    docs: Vec<BaselineDoc>,
}

#[derive(Debug, Deserialize)]
struct BaselineEntry(usize, String, f32, f32, u16, f32, f32, f32, u16);

#[derive(Debug, Deserialize)]
struct BaselineDoc {
    repo: String,
    rel: String,
    copies: usize,
    tracked_copies: usize,
    entries: Vec<BaselineEntry>,
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("op-pen-loader lives under <workspace>/crates/op-pen-loader")
        .to_path_buf()
}

fn parse_schema_weight(weight: Option<&SchemaFontWeight>) -> u16 {
    match weight {
        Some(SchemaFontWeight::Number(n)) => (*n).clamp(1, 1000) as u16,
        Some(SchemaFontWeight::Keyword(kw)) => match kw.to_ascii_lowercase().as_str() {
            "thin" => 100,
            "extralight" | "ultralight" => 200,
            "light" => 300,
            "normal" | "regular" => 400,
            "medium" => 500,
            "semibold" | "demibold" => 600,
            "bold" => 700,
            "extrabold" | "ultrabold" => 800,
            "black" | "heavy" => 900,
            other => other.parse::<u16>().unwrap_or(400),
        },
        None => 400,
    }
}

fn map_schema_style(style: Option<&SchemaFontStyle>) -> FontStyleKind {
    match style {
        Some(SchemaFontStyle::Italic) => FontStyleKind::Italic,
        _ => FontStyleKind::Normal,
    }
}

fn map_segment_style(style: Option<&SegmentFontStyle>, fallback: FontStyleKind) -> FontStyleKind {
    match style {
        Some(SegmentFontStyle::Italic) => FontStyleKind::Italic,
        Some(SegmentFontStyle::Normal) => FontStyleKind::Normal,
        None => fallback,
    }
}

fn locked_family_stack(authored: Option<&str>) -> String {
    let Some(raw) = authored else {
        return "Inter, Noto Sans SC, Roboto".to_string();
    };
    let mut picked = Vec::new();
    let mut saw_mono = false;
    let mut saw_serif = false;
    for part in raw.split(',') {
        let trimmed = part.trim().trim_matches(|c| c == '"' || c == '\'');
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("mono")
            || lower.contains("menlo")
            || lower.contains("courier")
            || lower.contains("consolas")
        {
            saw_mono = true;
        }
        if lower.contains("serif")
            || lower.contains("song")
            || lower.contains("garamond")
            || lower.contains("caslon")
            || lower.contains("times")
        {
            saw_serif = true;
        }
        if let Some(canonical) = BUNDLED_FAMILIES
            .iter()
            .find(|f| f.eq_ignore_ascii_case(trimmed))
        {
            if !picked.contains(canonical) {
                picked.push(*canonical);
            }
        }
    }
    if picked.is_empty() {
        if saw_mono {
            picked.push("JetBrains Mono");
        } else if saw_serif {
            picked.push("Noto Serif SC");
            picked.push("Libre Caslon Text");
        } else {
            picked.push("Inter");
        }
    }
    for fb in ["Inter", "Noto Sans SC", "Roboto"] {
        if !picked.contains(&fb) {
            picked.push(fb);
        }
    }
    picked.join(", ")
}

fn extract_text_nodes<'a>(nodes: &'a [PenNode], out: &mut Vec<&'a TextNode>) {
    for node in nodes {
        if let PenNode::Text(text) = node {
            out.push(text);
        }
        if let Some(children) = node.children_ref() {
            extract_text_nodes(children, out);
        }
    }
}

fn build_locked_jian_measure(root: &Path) -> JianTextMeasure {
    let mut fs = FontSystem::bundled_only();
    for rel in BUNDLED_FONT_REL_PATHS {
        let bytes = fs::read(root.join(rel))
            .unwrap_or_else(|e| panic!("failed to read bundled font {rel}: {e}"));
        fs.register_font_bytes(bytes)
            .unwrap_or_else(|e| panic!("failed to register bundled font {rel}: {e}"));
    }
    JianTextMeasure::with_font_system(fs)
}

fn resolve_doc_path(root: &Path, repo: &str, rel: &str) -> PathBuf {
    match repo {
        "openpencil" => root.join(rel),
        "jian" => {
            let vendored = root.join("vendor/jian").join(rel);
            if vendored.exists() {
                vendored
            } else {
                root.parent()
                    .map(|p| p.join("jian").join(rel))
                    .unwrap_or(vendored)
            }
        }
        other => panic!("unexpected corpus repo tag: {other}"),
    }
}

#[test]
fn corpus_paragraph_parity_matches_frozen_skia_baseline() {
    let root = workspace_root();
    let baseline: BaselineFixture = match std::env::var("CORPUS_BASELINE_PATH") {
        Ok(path) => {
            let raw = fs::read_to_string(&path).expect("read override baseline JSON");
            serde_json::from_str(&raw).expect("parse override baseline JSON")
        }
        Err(_) => serde_json::from_str(include_str!(
            "../fixtures/skia_corpus_paragraph_baseline.json"
        ))
        .expect("parse frozen corpus baseline JSON"),
    };

    assert_eq!(baseline.skia_baseline_commit, "638fd3b65");
    assert_eq!(baseline.docs.len(), baseline.parsed_unique_docs);

    let jian = build_locked_jian_measure(&root);

    let mut checked_docs = 0usize;
    let mut total_file_instances = 0usize;
    let mut total_tracked_instances = 0usize;
    let mut total_text_nodes = 0usize;

    let mut single_line_total = 0usize;
    let mut single_line_within_s2 = 0usize;
    let mut sum_rel_drift = 0.0_f64;
    let mut max_rel_drift = 0.0_f32;
    let mut max_abs_drift = 0.0_f32;
    let mut worst_width_samples: Vec<(f32, String)> = Vec::new();

    let mut wrapped_total = 0usize;
    let mut wrapped_line_matches = 0usize;
    let mut wrapped_mismatches: Vec<String> = Vec::new();
    let mut differing_files: Vec<(String, usize, usize)> = Vec::new();

    for bdoc in &baseline.docs {
        let doc_path = resolve_doc_path(&root, &bdoc.repo, &bdoc.rel);
        let content = fs::read_to_string(&doc_path)
            .unwrap_or_else(|e| panic!("failed to read corpus doc {}: {e}", doc_path.display()));
        let loaded = jian_ops_schema::load_str(&content)
            .unwrap_or_else(|e| panic!("failed to parse corpus doc {}: {e}", doc_path.display()));
        checked_docs += 1;
        total_file_instances += bdoc.copies;
        total_tracked_instances += bdoc.tracked_copies;

        let mut text_nodes = Vec::new();
        extract_text_nodes(&loaded.value.children, &mut text_nodes);
        if let Some(pages) = &loaded.value.pages {
            for page in pages {
                extract_text_nodes(&page.children, &mut text_nodes);
            }
        }

        let mut file_line_diffs = 0usize;
        for BaselineEntry(
            node_idx,
            expected_id,
            skia_nat_w,
            _skia_nat_h,
            skia_nat_lines,
            wrap_budget,
            skia_wrap_w,
            _skia_wrap_h,
            skia_wrap_lines,
        ) in &bdoc.entries
        {
            let node = text_nodes.get(*node_idx).unwrap_or_else(|| {
                panic!("{}:{} missing text node #{node_idx}", bdoc.repo, bdoc.rel)
            });
            assert_eq!(node.base.id, *expected_id);

            let base_size = node.font_size_px().unwrap_or(14.0) as f32;
            let base_weight = parse_schema_weight(node.font_weight.as_ref());
            let base_style = map_schema_style(node.font_style.as_ref());
            let base_spacing = node.letter_spacing.unwrap_or(0.0) as f32;
            let line_height = node.layout_line_height_multiplier().unwrap_or(0.0) as f32;

            let owned_runs: Vec<(String, String, f32, u16, FontStyleKind, f32)> =
                match &node.content {
                    TextContent::Plain(text) => vec![(
                        text.clone(),
                        locked_family_stack(node.font_family.as_deref()),
                        base_size,
                        base_weight,
                        base_style,
                        base_spacing,
                    )],
                    TextContent::Styled(segments) => segments
                        .iter()
                        .map(|seg| {
                            let fam = seg.font_family.as_deref().or(node.font_family.as_deref());
                            (
                                seg.text.clone(),
                                locked_family_stack(fam),
                                seg.font_size.unwrap_or(base_size),
                                seg.font_weight
                                    .map(|w| w.clamp(1, 1000) as u16)
                                    .unwrap_or(base_weight),
                                map_segment_style(seg.font_style.as_ref(), base_style),
                                base_spacing,
                            )
                        })
                        .collect(),
                };

            let runs: Vec<StyledRun<'_>> = owned_runs
                .iter()
                .map(|r| StyledRun {
                    text: &r.0,
                    font_family: Some(r.1.as_str()),
                    font_size: r.2,
                    font_weight: r.3,
                    font_style: r.4,
                    letter_spacing: r.5,
                })
                .collect();

            let nat = jian.measure(&MeasureRequest {
                runs: &runs,
                line_height,
                max_width: None,
            });
            let wrap = jian.measure(&MeasureRequest {
                runs: &runs,
                line_height,
                max_width: Some(*wrap_budget),
            });
            total_text_nodes += 1;

            if *skia_nat_lines == 1 && nat.line_count == 1 {
                single_line_total += 1;
                let abs_diff = (nat.width - *skia_nat_w).abs();
                let denom = skia_nat_w.max(nat.width).max(1.0);
                let rel_diff = abs_diff / denom;
                sum_rel_drift += f64::from(rel_diff);
                max_rel_drift = max_rel_drift.max(rel_diff);
                max_abs_drift = max_abs_drift.max(abs_diff);
                let s2_tol = (*skia_nat_w * 0.005).max(0.5);
                if abs_diff <= s2_tol {
                    single_line_within_s2 += 1;
                } else if worst_width_samples.len() < 40 {
                    worst_width_samples.push((
                        rel_diff,
                        format!(
                            "{}:{}#{} fam={:?} sz={} wt={} ls={} text={:?} skia={:.2} jian={:.2} dw={:+.2} ({:.2}%)",
                            bdoc.repo,
                            bdoc.rel,
                            expected_id,
                            owned_runs[0].1,
                            owned_runs[0].2,
                            owned_runs[0].3,
                            owned_runs[0].5,
                            owned_runs[0].0.chars().take(28).collect::<String>(),
                            skia_nat_w,
                            nat.width,
                            nat.width - *skia_nat_w,
                            rel_diff * 100.0,
                        ),
                    ));
                }
            }

            wrapped_total += 1;
            if wrap.line_count == *skia_wrap_lines {
                wrapped_line_matches += 1;
            } else {
                file_line_diffs += 1;
                if wrapped_mismatches.len() < 60 {
                    wrapped_mismatches.push(format!(
                        "{}:{}#{} budget={:.0} fam={:?} sz={} wt={} skia=({}L, w={:.2}) jian=({}L, w={:.2}) text={:?}",
                        bdoc.repo,
                        bdoc.rel,
                        expected_id,
                        wrap_budget,
                        owned_runs[0].1,
                        owned_runs[0].2,
                        owned_runs[0].3,
                        skia_wrap_lines,
                        skia_wrap_w,
                        wrap.line_count,
                        wrap.width,
                        owned_runs[0].0.chars().take(40).collect::<String>(),
                    ));
                }
            }
        }

        if file_line_diffs > 0 {
            differing_files.push((
                format!("{}:{}", bdoc.repo, bdoc.rel),
                file_line_diffs,
                bdoc.entries.len(),
            ));
        }
    }

    assert_eq!(total_text_nodes, baseline.unique_text_nodes);

    let mean_rel_pct = if single_line_total == 0 {
        0.0
    } else {
        (sum_rel_drift / single_line_total as f64) * 100.0
    };
    let within_s2_pct = if single_line_total == 0 {
        100.0
    } else {
        (single_line_within_s2 as f64 / single_line_total as f64) * 100.0
    };
    let line_match_pct = if wrapped_total == 0 {
        100.0
    } else {
        (wrapped_line_matches as f64 / wrapped_total as f64) * 100.0
    };

    eprintln!(
        "\n=== Wave 9 Full Corpus Paragraph Parity Audit ===\n\
         Unique docs checked: {checked_docs} (total valid files represented: {total_file_instances}, git-tracked files: {total_tracked_instances})\n\
         Unique text nodes:   {total_text_nodes} ({} total measure requests)\n\
         Single-line width:   {single_line_within_s2}/{single_line_total} ({within_s2_pct:.2}%) within max(0.5%, 0.5px) | mean={mean_rel_pct:.3}% max={:.2}% (max_abs={max_abs_drift:.2}px)\n\
         Wrapped line match:  {wrapped_line_matches}/{wrapped_total} ({line_match_pct:.2}%) | differing files: {}",
        total_text_nodes * 2,
        max_rel_drift * 100.0,
        differing_files.len(),
    );
    for (file, diffs, total) in &differing_files {
        eprintln!("  diff file: {file} ({diffs}/{total} nodes)");
    }
    for m in wrapped_mismatches.iter().take(25) {
        eprintln!("  wrap diff: {m}");
    }
    worst_width_samples.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, s) in worst_width_samples.iter().take(20) {
        eprintln!("  width diff: {s}");
    }

    assert!(
        line_match_pct >= 99.5,
        "wrapped paragraph line-count exact-match rate below 99.5% target: {line_match_pct:.2}% ({wrapped_line_matches}/{wrapped_total})"
    );
}

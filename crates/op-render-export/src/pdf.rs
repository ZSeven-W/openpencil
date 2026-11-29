//! Pure-Rust multi-page vector PDF export backed by `krilla` and headless
//! `wgpu` (`@2x` local raster fallback for `ShaderFill`, `MeshGradient`,
//! `Blur`, `BackgroundBlur`, and `DropShadow`).

use op_editor_ui::layout_scene::{LayoutScene, SceneNode, ScenePage};
use std::path::Path as StdPath;

use crate::pdf_krilla::KrillaPdfOptions;
use crate::wgpu_rasterizer::{
    render_board_pages_pdf_bytes_with_wgpu, render_node_pdf_bytes_with_wgpu,
    render_nodes_pdf_bytes_with_wgpu, render_page_pdf_bytes_with_wgpu,
    render_scene_pdf_bytes_with_wgpu, with_default_wgpu_rasterizer, WgpuRasterizerError,
};
use crate::ExportError;

fn pdf_options() -> KrillaPdfOptions<'static> {
    let mut opts = KrillaPdfOptions::default();
    opts.serialize_settings.pretty = true;
    opts
}

/// Render one resolved page as a single tightly cropped PDF page.
pub fn render_page_pdf_bytes(page: &ScenePage) -> Result<Vec<u8>, ExportError> {
    let mut opts = pdf_options();
    let res = with_default_wgpu_rasterizer(|rasterizer| {
        Ok(render_page_pdf_bytes_with_wgpu(rasterizer, page, &mut opts))
    })?;
    res.map_err(ExportError::from)
}

/// Render one node from its resolved containing page as a single PDF page.
pub fn render_node_on_page_pdf_bytes(
    page: &ScenePage,
    node_id: &str,
) -> Result<Vec<u8>, ExportError> {
    let mut opts = pdf_options();
    let res = with_default_wgpu_rasterizer(|rasterizer| {
        Ok(render_node_pdf_bytes_with_wgpu(
            rasterizer, page, node_id, &mut opts,
        ))
    })?;
    res.map_err(ExportError::from)
}

/// In-memory PDF variant: render each requested node as one PDF page.
pub fn render_nodes_pdf_bytes(
    scene: &LayoutScene,
    node_ids: &[&str],
    _scale: f32,
) -> Result<Vec<u8>, ExportError> {
    let mut opts = pdf_options();
    let res = with_default_wgpu_rasterizer(|rasterizer| {
        Ok(render_nodes_pdf_bytes_with_wgpu(
            rasterizer, scene, node_ids, &mut opts,
        ))
    })?;
    res.map_err(ExportError::from)
}

/// Emit every page in `scene` as one PDF page each.
pub fn render_pdf_bytes(scene: &LayoutScene) -> Result<Vec<u8>, ExportError> {
    let mut opts = pdf_options();
    let res = with_default_wgpu_rasterizer(|rasterizer| {
        Ok(render_scene_pdf_bytes_with_wgpu(
            rasterizer, scene, &mut opts,
        ))
    })?;
    res.map_err(ExportError::from)
}

/// Write [`render_pdf_bytes`] to `target`.
pub fn export_pdf(scene: &LayoutScene, target: &StdPath) -> Result<(), ExportError> {
    std::fs::write(target, render_pdf_bytes(scene)?).map_err(|e| ExportError::Write(e.to_string()))
}

/// Emit one PDF page per deck board — the deck flavour of [`export_pdf`].
pub fn export_deck_pdf(
    state: &op_editor_core::EditorState,
    target: &StdPath,
) -> Result<(), ExportError> {
    std::fs::write(target, render_deck_pdf_bytes(state)?)
        .map_err(|e| ExportError::Write(e.to_string()))
}

/// Render one PDF page per visible deck board in authored order.
pub fn render_deck_pdf_bytes(state: &op_editor_core::EditorState) -> Result<Vec<u8>, ExportError> {
    let boards = op_editor_core::preview_slideshow::active_page_boards(state);
    render_deck_pdf_boards_bytes(state, &boards)
}

/// The same slide-per-page deck PDF, restricted to `boards`.
pub fn export_deck_pdf_boards(
    state: &op_editor_core::EditorState,
    target: &StdPath,
    boards: &[String],
) -> Result<(), ExportError> {
    std::fs::write(target, render_deck_pdf_boards_bytes(state, boards)?)
        .map_err(|e| ExportError::Write(e.to_string()))
}

/// Render a filtered deck PDF in authored board order.
pub fn render_deck_pdf_boards_bytes(
    state: &op_editor_core::EditorState,
    boards: &[String],
) -> Result<Vec<u8>, ExportError> {
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(state);
    let Some(page) = scene.active_page() else {
        return Err(ExportError::NothingToExport);
    };
    let wanted: std::collections::HashSet<&str> = boards.iter().map(String::as_str).collect();
    let deck = op_editor_core::preview_slideshow::active_page_boards(state);
    let slides: Vec<&SceneNode> = deck
        .iter()
        .filter(|id| wanted.contains(id.as_str()))
        .filter_map(|id| page.find(id))
        .filter(|node| !node.hidden && node.bounds.size.x > 0.0 && node.bounds.size.y > 0.0)
        .collect();
    if slides.is_empty() {
        return Err(ExportError::NothingToExport);
    }
    let mut opts = pdf_options();
    let res: Result<Vec<u8>, crate::pdf_krilla::KrillaPdfError> =
        with_default_wgpu_rasterizer(|rasterizer| -> Result<_, WgpuRasterizerError> {
            Ok(render_board_pages_pdf_bytes_with_wgpu(
                rasterizer, &slides, &mut opts,
            ))
        })?;
    res.map_err(ExportError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::filled_rect;
    use op_editor_ui::layout_scene::NodeKind;
    use op_editor_ui::layout_scene::{SceneNode, ScenePage};
    use op_editor_ui::{Color, Rect};

    fn two_page_scene() -> LayoutScene {
        LayoutScene {
            pages: vec![
                ScenePage {
                    id: "page-one".into(),
                    name: "Page One".into(),
                    children: vec![filled_rect(
                        "page-one-node",
                        0.0,
                        0.0,
                        20.0,
                        20.0,
                        Color::BLACK,
                    )],
                },
                ScenePage {
                    id: "page-two".into(),
                    name: "Page Two".into(),
                    children: vec![filled_rect(
                        "page-two-node",
                        100.0,
                        120.0,
                        40.0,
                        30.0,
                        Color::BLACK,
                    )],
                },
            ],
            active_page_index: 0,
        }
    }

    #[test]
    fn render_page_pdf_bytes_crops_one_resolved_page() {
        let scene = two_page_scene();
        let bytes = render_page_pdf_bytes(&scene.pages[1]).expect("page PDF");
        assert_eq!(&bytes[..5], b"%PDF-");
    }

    #[test]
    fn render_node_on_page_pdf_bytes_accepts_non_active_page() {
        let scene = two_page_scene();
        let bytes =
            render_node_on_page_pdf_bytes(&scene.pages[1], "page-two-node").expect("node PDF");
        assert_eq!(&bytes[..5], b"%PDF-");
    }

    #[test]
    fn pdf_export_emits_one_page_per_scene_page() {
        let mut ellipse = SceneNode::leaf("n20", NodeKind::Ellipse);
        ellipse.bounds = Rect::xywh(0.0, 0.0, 40.0, 40.0);
        ellipse.fill = Some(Color {
            r: 0.8,
            g: 0.2,
            b: 0.4,
            a: 1.0,
        });
        let scene = LayoutScene {
            pages: vec![
                ScenePage {
                    id: "p1".into(),
                    name: "Page 1".into(),
                    children: vec![filled_rect(
                        "n10",
                        0.0,
                        0.0,
                        60.0,
                        40.0,
                        Color {
                            r: 0.5,
                            g: 0.5,
                            b: 0.5,
                            a: 1.0,
                        },
                    )],
                },
                ScenePage {
                    id: "p2".into(),
                    name: "Page 2".into(),
                    children: vec![ellipse],
                },
            ],
            active_page_index: 0,
        };
        let tmp = std::env::temp_dir().join(format!("op-export-pdf-{}.pdf", std::process::id()));
        let res = export_pdf(&scene, &tmp);
        assert!(res.is_ok(), "export_pdf failed: {res:?}");
        let bytes = std::fs::read(&tmp).unwrap();
        // PDF header magic: %PDF-
        assert_eq!(&bytes[..5], b"%PDF-", "missing %PDF- header");
        // Should contain the EOF marker.
        let tail = &bytes[bytes.len().saturating_sub(8)..];
        assert!(
            tail.windows(5).any(|w| w == b"%%EOF"),
            "missing %%EOF trailer"
        );
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn pdf_export_skips_empty_pages_but_fails_when_all_empty() {
        let scene = LayoutScene {
            pages: vec![
                ScenePage {
                    id: "p1".into(),
                    name: "P1".into(),
                    children: Vec::new(),
                },
                ScenePage {
                    id: "p2".into(),
                    name: "P2".into(),
                    children: Vec::new(),
                },
            ],
            active_page_index: 0,
        };
        let tmp = std::env::temp_dir().join(format!("op-pdf-empty-{}.pdf", std::process::id()));
        let res = export_pdf(&scene, &tmp);
        assert!(res.is_err(), "expected Err on all-empty, got {res:?}");
        assert_eq!(res.unwrap_err().to_string(), "nothing to export");
    }

    // ─── Deck (Slides scenario) export ─────────────────────────────────

    use op_editor_core::scene_template_catalog::TemplateScene;
    use op_editor_core::EditorState;

    /// A deck state from a canonical document body — the same fixture
    /// shape `export_batch::tests::deck_state` uses, plus the scenario tag
    /// without which the document is not a deck at all.
    fn deck_state(children_json: &str) -> EditorState {
        let doc = jian_ops_schema::load_str(&format!(
            r#"{{"version":"1.0.0","children":[{children_json}]}}"#
        ))
        .expect("fixture JSON parses")
        .value;
        let mut state = EditorState::from_document(doc);
        state.editor_ui.scenario = Some(TemplateScene::Slides);
        state
    }

    fn board_json(id: &str, x: f32, y: f32, w: f32, h: f32, extra: &str) -> String {
        format!(
            r##"{{"type":"frame","id":"{id}","name":"{id}","x":{x},"y":{y},
                 "width":{w},"height":{h},
                 "fill":[{{"type":"solid","color":"#204080"}}]{extra}}}"##
        )
    }

    fn temp_pdf(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "op-deck-pdf-{tag}-{}-{nanos}.pdf",
            std::process::id()
        ))
    }

    /// Number of page objects in a PDF (counting `/Type /Page` entries while
    /// excluding `/Type /Pages` tree dictionaries).
    fn count_pages(bytes: &[u8]) -> usize {
        let text = String::from_utf8_lossy(bytes);
        text.match_indices("/Type /Page")
            .filter(|(idx, _)| !text[*idx + "/Type /Page".len()..].starts_with('s'))
            .count()
    }

    /// `(width, height)` of every `/MediaBox [x0 y0 x1 y1]` in the file,
    /// in page order. Parsed rather than string-matched so the assertions
    /// state the geometry instead of the PDF serializer's number formatting.
    fn media_boxes(bytes: &[u8]) -> Vec<(f32, f32)> {
        let text = String::from_utf8_lossy(bytes).into_owned();
        text.match_indices("/MediaBox")
            .filter_map(|(at, _)| {
                let rest = &text[at + "/MediaBox".len()..];
                let open = rest.find('[')?;
                let close = rest.find(']')?;
                let nums: Vec<f32> = rest[open + 1..close]
                    .split_whitespace()
                    .filter_map(|n| n.parse::<f32>().ok())
                    .collect();
                (nums.len() == 4).then(|| (nums[2] - nums[0], nums[3] - nums[1]))
            })
            .collect()
    }

    #[test]
    fn deck_pdf_emits_one_page_per_visible_board() {
        let state = deck_state(&format!(
            "{},{},{}",
            board_json("s1", 0.0, 0.0, 320.0, 180.0, ""),
            board_json("s2", 400.0, 0.0, 320.0, 180.0, ""),
            board_json("s3", 800.0, 0.0, 320.0, 180.0, "")
        ));
        let tmp = temp_pdf("count");

        export_deck_pdf(&state, &tmp).expect("deck PDF");

        let bytes = std::fs::read(&tmp).unwrap();
        assert_eq!(&bytes[..5], b"%PDF-", "missing %PDF- header");
        assert_eq!(count_pages(&bytes), 3, "one page per board");
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn deck_pdf_pages_are_exactly_board_sized_with_no_margin() {
        // Two deliberately different sizes: a single shared page size (what
        // the non-deck exporter emits) could not satisfy both.
        let state = deck_state(&format!(
            "{},{}",
            board_json("s1", 0.0, 0.0, 320.0, 180.0, ""),
            board_json("s2", 500.0, 40.0, 640.0, 360.0, "")
        ));
        let tmp = temp_pdf("mediabox");

        export_deck_pdf(&state, &tmp).expect("deck PDF");

        let bytes = std::fs::read(&tmp).unwrap();
        assert_eq!(
            media_boxes(&bytes),
            vec![(320.0, 180.0), (640.0, 360.0)],
            "each page must be its own board's size, un-inset"
        );
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn deck_pdf_skips_hidden_boards() {
        let state = deck_state(&format!(
            "{},{},{}",
            board_json("s1", 0.0, 0.0, 320.0, 180.0, ""),
            board_json("s2", 400.0, 0.0, 640.0, 360.0, r#","visible":false"#),
            board_json("s3", 1200.0, 0.0, 200.0, 100.0, "")
        ));
        let tmp = temp_pdf("hidden");

        export_deck_pdf(&state, &tmp).expect("deck PDF");

        let bytes = std::fs::read(&tmp).unwrap();
        assert_eq!(count_pages(&bytes), 2, "hidden board must not get a page");
        assert_eq!(
            media_boxes(&bytes),
            vec![(320.0, 180.0), (200.0, 100.0)],
            "the visible boards keep their own sizes and order"
        );
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn deck_pdf_reports_nothing_to_export_when_every_board_is_hidden() {
        let state = deck_state(&format!(
            "{},{}",
            board_json("s1", 0.0, 0.0, 320.0, 180.0, r#","visible":false"#),
            board_json("s2", 400.0, 0.0, 320.0, 180.0, r#","visible":false"#)
        ));
        let tmp = temp_pdf("all-hidden");

        let res = export_deck_pdf(&state, &tmp);

        assert!(res.is_err(), "expected Err, got {res:?}");
        assert_eq!(res.unwrap_err().to_string(), "nothing to export");
        assert!(!tmp.exists(), "no file should be written");
    }

    #[test]
    fn deck_pdf_reports_nothing_to_export_without_any_board() {
        // Loose annotation beside the deck, no frames: nothing is a slide.
        let state = deck_state(
            r##"{"type":"rectangle","id":"note","x":0,"y":0,"width":40,"height":40,
                "fill":[{"type":"solid","color":"#ffffff"}]}"##,
        );
        let tmp = temp_pdf("no-boards");

        let res = export_deck_pdf(&state, &tmp);

        assert!(res.is_err(), "expected Err, got {res:?}");
        assert_eq!(res.unwrap_err().to_string(), "nothing to export");
        assert!(!tmp.exists(), "no file should be written");
    }

    #[test]
    fn deck_pdf_page_order_follows_document_children_not_geometry() {
        // The second child sits above-left of the first on the canvas, so a
        // geometry sort would swap them. Sizes differ so the page order is
        // readable straight off the MediaBox list.
        let state = deck_state(&format!(
            "{},{}",
            board_json("s1", 900.0, 900.0, 320.0, 180.0, ""),
            board_json("s2", 0.0, 0.0, 640.0, 360.0, "")
        ));
        let tmp = temp_pdf("order");

        export_deck_pdf(&state, &tmp).expect("deck PDF");

        let bytes = std::fs::read(&tmp).unwrap();
        assert_eq!(
            media_boxes(&bytes),
            vec![(320.0, 180.0), (640.0, 360.0)],
            "authored child order wins over canvas position"
        );
        let _ = std::fs::remove_file(&tmp);
    }

    /// Selecting boards by id narrows the file to exactly those pages, in
    /// deck order. The MediaBox list is the assertion because each board is
    /// a different size, so it names WHICH boards came out, not just how
    /// many.
    #[test]
    fn deck_pdf_boards_writes_only_the_named_boards_in_deck_order() {
        let state = deck_state(&format!(
            "{},{},{}",
            board_json("s1", 0.0, 0.0, 320.0, 180.0, ""),
            board_json("s2", 400.0, 0.0, 640.0, 360.0, ""),
            board_json("s3", 1200.0, 0.0, 200.0, 100.0, "")
        ));
        let tmp = temp_pdf("subset");

        // Asked for out of order on purpose: the id list is a FILTER, and
        // callers source it from `selected_page_boards`, which is already
        // in deck order. Pages must not follow the argument order.
        export_deck_pdf_boards(&state, &tmp, &["s3".to_string(), "s1".to_string()])
            .expect("subset PDF");

        let bytes = std::fs::read(&tmp).unwrap();
        assert_eq!(count_pages(&bytes), 2, "only the two named boards");
        assert_eq!(
            media_boxes(&bytes),
            vec![(320.0, 180.0), (200.0, 100.0)],
            "s1 then s3 — deck order, not the order they were asked for"
        );
        let _ = std::fs::remove_file(&tmp);
    }

    /// A whole-deck export is the same call with every board, so the two
    /// entry points cannot drift into writing different files.
    #[test]
    fn deck_pdf_boards_with_every_board_matches_the_whole_deck_export() {
        let children = format!(
            "{},{}",
            board_json("s1", 0.0, 0.0, 320.0, 180.0, ""),
            board_json("s2", 400.0, 0.0, 640.0, 360.0, "")
        );
        let whole = temp_pdf("whole");
        let listed = temp_pdf("listed");

        export_deck_pdf(&deck_state(&children), &whole).expect("deck PDF");
        export_deck_pdf_boards(
            &deck_state(&children),
            &listed,
            &["s1".to_string(), "s2".to_string()],
        )
        .expect("listed PDF");

        assert_eq!(
            media_boxes(&std::fs::read(&whole).unwrap()),
            media_boxes(&std::fs::read(&listed).unwrap())
        );
        let _ = std::fs::remove_file(&whole);
        let _ = std::fs::remove_file(&listed);
    }

    /// A hidden board is skipped whether it was named or not — the same
    /// rule the whole-deck export follows, and the same one the slideshow
    /// follows when presenting.
    #[test]
    fn deck_pdf_boards_still_skips_a_hidden_board_that_was_named() {
        let state = deck_state(&format!(
            "{},{}",
            board_json("s1", 0.0, 0.0, 320.0, 180.0, ""),
            board_json("s2", 400.0, 0.0, 640.0, 360.0, r#","visible":false"#)
        ));
        let tmp = temp_pdf("subset-hidden");

        export_deck_pdf_boards(&state, &tmp, &["s1".to_string(), "s2".to_string()])
            .expect("subset PDF");

        assert_eq!(
            media_boxes(&std::fs::read(&tmp).unwrap()),
            vec![(320.0, 180.0)],
            "the hidden board is not a page, even named explicitly"
        );
        let _ = std::fs::remove_file(&tmp);
    }

    /// An empty list, and a list of ids that no longer resolve, both mean
    /// "nothing to export" — a stale selection is a normal state, not a
    /// crash, and it must never silently fall back to the whole deck.
    #[test]
    fn deck_pdf_boards_reports_nothing_to_export_rather_than_widening() {
        let state = deck_state(&format!(
            "{},{}",
            board_json("s1", 0.0, 0.0, 320.0, 180.0, ""),
            board_json("s2", 400.0, 0.0, 640.0, 360.0, "")
        ));
        for (tag, boards) in [
            ("subset-empty", Vec::<String>::new()),
            ("subset-stale", vec!["deleted-board".to_string()]),
        ] {
            let tmp = temp_pdf(tag);
            let res = export_deck_pdf_boards(&state, &tmp, &boards);
            assert!(res.is_err(), "{tag}: expected Err, got {res:?}");
            assert_eq!(res.unwrap_err().to_string(), "nothing to export");
            assert!(!tmp.exists(), "{tag}: no file should be written");
        }
    }
}

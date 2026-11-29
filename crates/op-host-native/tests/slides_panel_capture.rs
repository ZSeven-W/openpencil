//! End-to-end capture of the left rail's slides tab against a real deck
//! template: open `pitch-deck-dark.op`, paint frames until every board
//! thumbnail has rendered, and write the rail out as a PNG for review.
//!
//! Also reports the per-thumbnail render cost, which is the number the
//! per-frame budget in `slides_panel_thumbs.rs` is sized against. Set
//! `OPENPENCIL_SLIDES_PANEL_SHOT` to a path to keep the image; without
//! it the test still runs the whole loop and asserts the rail filled in.
//!
//! Windows-gated like every other test that solves layout through
//! `jian_skia::SkiaMeasure`.

#![cfg(all(feature = "desktop-host", not(target_os = "windows")))]

use op_editor_core::scene_template_catalog::TemplateScene;
use op_editor_core::{EditorState, LeftPanelTab};
use op_host_native::{encode_rgba8_to_png, WgpuDesktopRenderer, WidgetHostNative};

const VW: u32 = 1_400;
const VH: u32 = 900;
const TEMPLATE: &str =
    include_str!("../../op-editor-core/assets/scene_templates/pitch-deck-dark.op");

#[test]
fn a_real_deck_fills_the_rail_with_rendered_thumbnails() {
    let document = jian_ops_schema::load_str(TEMPLATE)
        .expect("the pitch-deck-dark template parses")
        .value;
    let mut host = WidgetHostNative::new();
    let mut state = EditorState::from_document(document);
    state.editor_ui.scenario = Some(TemplateScene::Slides);
    host.install_imported_state(state);
    host.editor_state_mut().editor_ui.slides_panel.tab = LeftPanelTab::Slides;
    host.editor_state_mut().editor_ui.slide_thumbnails_supported = true;

    let mut renderer =
        WgpuDesktopRenderer::new_headless(VW, VH, 1.0).expect("headless wgpu renderer");

    let mut now_ms = 1_000u64;
    let mut frames = 0;
    let started = std::time::Instant::now();
    for _ in 0..40 {
        host.set_now_ms(now_ms);
        let _ = renderer
            .paint_host_to_rgba8(&mut host)
            .expect("paint slides panel frame");
        frames += 1;
        if host.slide_thumbnail_render_count() >= 6 {
            break;
        }
        now_ms += 500;
    }
    let elapsed = started.elapsed();
    now_ms += 500;
    host.set_now_ms(now_ms);
    let last_rgba = renderer
        .paint_host_to_rgba8(&mut host)
        .expect("paint settling slides panel frame");

    let rendered = host.slide_thumbnail_render_count();
    assert_eq!(
        rendered, 6,
        "every board in the deck got a thumbnail (after {frames} frames)"
    );
    assert!(
        frames <= 5,
        "six thumbnails should take about three painting frames, took {frames}"
    );
    eprintln!(
        "slides panel: {rendered} thumbnails over {frames} frames in {:?} \
         (~{:?} per thumbnail, paint pass included)",
        elapsed,
        elapsed / rendered.max(1) as u32
    );

    if let Ok(path) = std::env::var("OPENPENCIL_SLIDES_PANEL_SHOT") {
        let crop_w = 320u32;
        let mut cropped = Vec::with_capacity((crop_w * VH * 4) as usize);
        for y in 0..VH {
            let row_start = (y * VW * 4) as usize;
            cropped.extend_from_slice(&last_rgba[row_start..row_start + (crop_w * 4) as usize]);
        }
        let data = encode_rgba8_to_png(&cropped, crop_w, VH).expect("encode PNG");
        std::fs::write(&path, &data).expect("write the shot");
        eprintln!("slides panel shot written to {path}");
    }
}

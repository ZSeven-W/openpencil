//! Process-isolated integration tests for `op-pen-loader`'s `jian-text-measure`
//! seam activation and dual-run switching.
//!
//! Lives in `tests/` (separate binary) so mutating the process-global
//! `INSTALLED_FACTORY` / `SEAM_EPOCH` never races against concurrent
//! `SceneBuildCache` unit tests inside `src/lib.rs`.

#![cfg(feature = "jian-text-measure")]

use std::sync::Mutex;

use op_editor_core::EditorState;
use op_pen_loader::editor_state_to_layout_scene;
use op_pen_loader::{
    active_measure_backend_kind, clear_measure_backend_factory, install_jian_text_measure_backend,
    layout_measure_backend, load_canonical, use_jian_text_measure_backend, MeasureBackendKind,
    MeasureSeamError, SceneBuildCache,
};

static INTEGRATION_SEAM_LOCK: Mutex<()> = Mutex::new(());

fn card_state() -> EditorState {
    let src = r##"{
      "version": "1.1",
      "pages": [{
        "id": "p1",
        "name": "Card",
        "children": [{
          "type": "frame",
          "id": "card",
          "x": 20,
          "y": 20,
          "width": 300,
          "height": "fit_content",
          "layout": "vertical",
          "padding": 16,
          "gap": 10,
          "children": [
            {
              "type": "text",
              "id": "title",
              "content": "Welcome Back",
              "fontSize": 22,
              "fontWeight": 700,
              "lineHeight": 1.3
            },
            {
              "type": "text",
              "id": "body",
              "width": 268,
              "height": "fit_content",
              "textGrowth": "fixed-width",
              "content": "Pure-Rust typography integrates cleanly through the Strangler-Fig seam.",
              "fontSize": 14,
              "lineHeight": 1.4
            }
          ]
        }]
      }],
      "children": []
    }"##;
    let doc = load_canonical(src).expect("fixture parses").value;
    EditorState::from_document(doc)
}

#[test]
fn jian_text_seam_install_replace_invalidate_and_clear() {
    let _guard = INTEGRATION_SEAM_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    clear_measure_backend_factory();

    let expected_default = MeasureBackendKind::JianText;
    assert_eq!(active_measure_backend_kind(), expected_default);

    install_jian_text_measure_backend().expect("first install succeeds");
    assert_eq!(active_measure_backend_kind(), MeasureBackendKind::JianText);
    assert!(matches!(
        install_jian_text_measure_backend(),
        Err(MeasureSeamError::AlreadyInstalled {
            current: MeasureBackendKind::JianText
        })
    ));

    let state = card_state();
    let mut cache = SceneBuildCache::new();
    let first_scene = cache
        .maybe_rebuild(&state)
        .expect("initial scene builds via jian-text");
    assert!(
        cache.maybe_rebuild(&state).is_none(),
        "unchanged state + epoch hits SceneBuildCache"
    );

    // Replacing the factory bumps SEAM_EPOCH and invalidates SceneBuildCache.
    use_jian_text_measure_backend();
    let rebuilt_scene = cache
        .maybe_rebuild(&state)
        .expect("seam replacement invalidates SceneBuildCache");
    let first_bounds = first_scene
        .active_page()
        .unwrap()
        .find("card")
        .unwrap()
        .bounds;
    let rebuilt_bounds = rebuilt_scene
        .active_page()
        .unwrap()
        .find("card")
        .unwrap()
        .bounds;
    assert_eq!(first_bounds.size.x, 300.0);
    assert!(first_bounds.size.y > 70.0);
    assert_eq!(first_bounds, rebuilt_bounds);

    let backend = layout_measure_backend();
    let runs = [jian_core::layout::measure::StyledRun {
        text: "预计12分钟",
        font_family: None,
        font_size: 13.0,
        font_weight: 400,
        font_style: jian_core::layout::measure::FontStyleKind::Normal,
        letter_spacing: 0.0,
    }];
    let measured = backend.measure(&jian_core::layout::measure::MeasureRequest {
        runs: &runs,
        line_height: 0.0,
        max_width: None,
    });
    assert!(measured.width > 30.0 && measured.height > 10.0);

    clear_measure_backend_factory();
    assert_eq!(active_measure_backend_kind(), expected_default);
}

#[test]
fn default_jian_text_scene_bounds_match_explicit_factory_install() {
    let _guard = INTEGRATION_SEAM_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    clear_measure_backend_factory();
    assert_eq!(active_measure_backend_kind(), MeasureBackendKind::JianText);

    let state = card_state();
    let default_scene = editor_state_to_layout_scene(&state);

    use_jian_text_measure_backend();
    assert_eq!(active_measure_backend_kind(), MeasureBackendKind::JianText);
    let factory_scene = editor_state_to_layout_scene(&state);

    clear_measure_backend_factory();
    assert_eq!(active_measure_backend_kind(), MeasureBackendKind::JianText);

    let default_card = default_scene
        .active_page()
        .unwrap()
        .find("card")
        .unwrap()
        .bounds;
    let factory_card = factory_scene
        .active_page()
        .unwrap()
        .find("card")
        .unwrap()
        .bounds;
    assert_eq!(default_card, factory_card);
    assert_eq!(default_card.size.x, 300.0);
    assert!(default_card.size.y > 70.0 && default_card.size.y < 180.0);
}

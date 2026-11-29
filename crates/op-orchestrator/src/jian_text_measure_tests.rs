//! Verifies that `op-orchestrator`'s `jian-text-measure` feature cleanly
//! forwards pure-Rust `op_pen_loader::JianTextMeasure` for orchestrator layout
//! and geometry validation.

use std::rc::Rc;

use op_editor_core::EditorState;
use op_pen_loader::{pen_document_to_payload_with_measure, JianTextMeasure};

#[test]
fn orchestrator_forwards_jian_text_measure_for_document_layout() {
    let src = r##"{
      "version": "1.1",
      "pages": [{
        "id": "p1",
        "name": "Hero",
        "children": [{
          "type": "frame",
          "id": "hero",
          "x": 0,
          "y": 0,
          "width": 360,
          "height": "fit_content",
          "layout": "vertical",
          "padding": 16,
          "gap": 8,
          "children": [
            {
              "type": "text",
              "id": "headline",
              "content": "Design faster with pure-Rust typography",
              "fontSize": 22,
              "fontWeight": 700,
              "lineHeight": 1.25
            },
            {
              "type": "text",
              "id": "subcopy",
              "width": 328,
              "height": "fit_content",
              "textGrowth": "fixed-width",
              "content": "Orchestrator geometry checks run deterministically through op-pen-loader's JianTextMeasure backend.",
              "fontSize": 14,
              "lineHeight": 1.4
            }
          ]
        }]
      }],
      "children": []
    }"##;

    let doc = op_pen_loader::load_canonical(src)
        .expect("canonical hero fixture loads")
        .value;
    let state = EditorState::from_document(doc);
    let loaded = pen_document_to_payload_with_measure(&state.doc, Rc::new(JianTextMeasure::new()));
    let hero = &loaded.payload.pages[0].children[0];
    assert_eq!(hero.schema_id, "hero");
    assert_eq!(hero.w, 360.0);
    assert!(
        hero.h > 60.0,
        "hero frame must expand to fit shaped text: h={}",
        hero.h
    );
    assert_eq!(hero.children.len(), 2);
    assert!(hero.children[0].w > 100.0 && hero.children[0].h > 20.0);
    assert_eq!(hero.children[1].w, 328.0);
    assert!(hero.children[1].h > 30.0);
}

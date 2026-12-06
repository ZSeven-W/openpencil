//! Canonical `.op` (`PenDocument`) → `LayoutScene` loader / adapter.
//!
//! Extracted from `op-host-desktop` so library crates (notably
//! `op-host-native`) can reuse the conversion without
//! depending on a binary crate.
//!
//! Three layers:
//!
//! - [`adapter`] bridges `jian_ops_schema::PenDocument` → the
//!   layout-resolved [`payload::DocPayload`], running
//!   `jian-core::LayoutEngine` + `jian_text::JianMeasure` to bake
//!   flex layout into AABB rects.
//! - [`payload`] holds the `DocPayload` serde DTOs + the strict /
//!   best-effort `load_canonical` parser.
//! - [`layout_scene`] re-shapes a resolved `DocPayload` into the
//!   paint-only `jian_scene::layout_scene::LayoutScene`.
//!
//! Pure-Rust and wasm32-clean (`jian-text` without rasterization). The `rfd`
//! Save/Open dialogs + error dialogs stay in `openpencil-desktop/src/persistence.rs`.

mod adapter;
mod authored_geometry;
mod editor_meta;
mod editor_meta_error;
mod editor_meta_family;
mod editor_meta_import;
mod editor_meta_share;
mod editor_scene;
mod effects;
mod full_content_snapshot;
mod initial_text_snapshot;
mod layout_repair;
mod layout_scene;
mod legacy_payload_repair;
mod library;
mod table_default_snapshot;
// Memoization cache for the active text measurement backend (`jian-text-measure`
// or an injected host `MeasureBackendFactory`).
#[cfg(test)]
mod active_page_scene_tests;
#[cfg(test)]
mod geometry_mode_scene_tests;
#[cfg(test)]
mod html_import_scene_tests;
#[cfg(test)]
mod image_drop_scene_tests;
#[cfg(feature = "jian-text-measure")]
mod jian_text_measure;
#[cfg(all(test, feature = "jian-text-measure"))]
mod jian_text_parity_tests;
mod measure_backend;
mod measure_cache;
mod path_bounds;
#[cfg(test)]
mod property_edit_scene_tests;
mod scene_cache;
mod shader_motion;
mod shader_preset;
#[cfg(test)]
mod snapshot_scene_tests;

pub(crate) use measure_backend::current_font_generation;
mod style_payload;
mod text_style;
mod widget_payload;

#[cfg(test)]
mod path_layout_tests;
#[cfg(test)]
mod widget_payload_tests;

pub mod payload;
pub mod variables;

/// Build a paint-only, layout-resolved `LayoutScene` from an
/// `EditorState`. Reuses the same jian `LayoutEngine` + `jian-text`
/// (`JianTextMeasure`) flex pass as the canonical `.op` loader (via
/// [`pen_document_to_payload`]) and resolves variable `$ref` fills
/// against the editor's variables + active theme. Builds the scene
/// directly from the layout-resolved `DocPayload` — no intermediate
/// shell-core `Document`.
pub use editor_scene::{
    editor_state_to_active_page_export_layout_scene,
    editor_state_to_active_page_full_content_export_layout_scene,
    editor_state_to_active_page_layout_scene, editor_state_to_export_layout_scene,
    editor_state_to_layout_scene,
};
pub use layout_scene::{
    pen_document_to_layout_scene, pen_document_to_layout_scene_for_preview,
    pen_document_to_layout_scene_for_preview_with_measure,
    pen_document_to_layout_scene_with_geometry_mode,
};
/// Skips the layout-scene rebuild when the document / active theme / active page
/// are unchanged — the hosts hold one and drive `refresh_layout_scene` through it.
pub use scene_cache::SceneBuildCache;

pub use adapter::pages::layout_measure_backend;
#[cfg(feature = "jian-text-measure")]
pub use jian_text_measure::{
    install_jian_text_measure_backend, register_bundled_fonts, use_jian_text_measure_backend,
    JianTextMeasure, JianTextMeasureFactory,
};
pub use measure_backend::{
    active_measure_backend_kind, clear_measure_backend_factory, install_measure_backend_factory,
    replace_measure_backend_factory, MeasureBackendFactory, MeasureBackendKind, MeasureSeamError,
};

// Re-exports so `openpencil-desktop`'s existing call sites change
// minimally.
pub use adapter::{
    build_var_table, pen_document_to_payload, pen_document_to_payload_preserving_geometry,
    pen_document_to_payload_with_measure, root_authored_origin, root_available_size, LoadedDoc,
};
pub use editor_meta::{
    apply_editor_meta, apply_editor_meta_or_legacy_fallback, extract_editor_meta,
    extract_editor_meta_with_report, write_source_with_current_schema,
    write_source_with_editor_meta, EditorMeta, EditorMetaExtraction,
};
pub use editor_meta_error::EditorMetaWriteError;
pub use effects::{
    background_blur_effect, effects_from_payload, effects_from_payload_ref, effects_to_payload,
    shadows_from_canonical, GlassPayload, ShadowPayload,
};
pub use library::{
    merge_library_into_state, merge_library_src_into_state, LibraryMergeError, LibraryMergeReport,
};
pub use payload::{
    load_canonical, normalize_video_alias, write_normalized_source_with_current_schema, DocPayload,
    NodePayload, NormalizedWriteError, PagePayload, StrokePayload,
};
pub use variables::{var_table_from_payload, var_table_to_payload, VarTablePayload};

/// Build a shell-core [`VariableTable`] that reflects an
/// [`op_editor_core::EditorState`]'s full variable/theme state — the
/// persisted definitions (`EditorState.doc.variables` / `.themes`) AND
/// the transient editor selection (`EditorState.ui.variables`: the
/// active-theme map + the `fill_refs` / `stroke_refs` resolution
/// caches).
///
/// This is the variable-aware companion to
/// [`editor_state_to_layout_scene`]: the scene builder resolves each
/// node's `$ref` fills / strokes against this table so the produced
/// `LayoutScene` carries only concrete, paintable colours.
///
/// Lives here, not in `op-editor-core`: it materializes a
/// `shell-core::VariableTable`, and `op-editor-core` must stay free of
/// any shell-core dependency to keep its `wasm32-unknown-unknown`
/// invariant.
///
/// [`VariableTable`]: op_editor_core::scene_vars::VariableTable
pub fn editor_state_var_table(
    state: &op_editor_core::EditorState,
) -> op_editor_core::scene_vars::VariableTable {
    use op_editor_core::NodeId;
    // Persisted definitions + theme axes — `EditorState.doc` is a
    // `PenDocument`, so `build_var_table` harvests them directly.
    let mut table = build_var_table(&state.doc);
    // Transient selection / caches from `EditorState.ui.variables`.
    let ui = &state.ui.variables;
    table.active_theme = ui.active_theme.clone();
    for (node_id, var_name) in &ui.fill_refs {
        table
            .fill_refs
            .insert(NodeId::new(node_id.as_str()), var_name.clone());
    }
    for (node_id, var_name) in &ui.stroke_refs {
        table
            .stroke_refs
            .insert(NodeId::new(node_id.as_str()), var_name.clone());
    }
    table
}

#[cfg(test)]
mod editor_state_var_table_tests {
    use super::editor_state_var_table;
    use jian_ops_schema::variable::{VariableKind, VariableScalar};
    use op_editor_core::EditorState;
    use op_editor_core::NodeId;
    use std::collections::BTreeMap;

    #[test]
    fn folds_persisted_variables_themes_and_transient_selection() {
        let mut state = EditorState::new();
        // Persisted: a Color variable + a theme axis.
        state.create_variable(
            "brand",
            VariableKind::Color,
            VariableScalar::Str("#ff8800".into()),
        );
        let mut themes = BTreeMap::new();
        themes.insert(
            "mode".to_string(),
            vec!["light".to_string(), "dark".to_string()],
        );
        state.doc.themes = Some(themes);
        // Transient: active-theme selection + a fill ref cache entry.
        state.set_active_axis_value("mode", "dark");
        state
            .ui
            .variables
            .fill_refs
            .insert(op_editor_core::NodeId::new("n7"), "brand".into());

        let table = editor_state_var_table(&state);
        // Persisted definitions came across.
        assert_eq!(table.variables.len(), 1);
        assert_eq!(table.variables[0].name, "brand");
        assert_eq!(table.themes.len(), 1);
        assert_eq!(table.themes[0].name, "mode");
        // Transient selection + caches came across.
        assert_eq!(table.active_theme.get("mode"), Some(&"dark".to_string()));
        assert_eq!(
            table.fill_refs.get(&NodeId::new("n7")),
            Some(&"brand".to_string())
        );
        // The table resolves the variable to its colour.
        assert!(table.resolve_color("brand").is_some());
    }

    #[test]
    fn empty_editor_state_yields_empty_table() {
        let state = EditorState::new();
        let table = editor_state_var_table(&state);
        assert!(table.variables.is_empty());
        assert!(table.themes.is_empty());
        assert!(table.active_theme.is_empty());
    }
}

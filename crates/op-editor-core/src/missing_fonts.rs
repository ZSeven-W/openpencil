//! Missing-font detection for the post-load prompt.
//!
//! This module is platform-free: the diff runs against the family snapshots
//! both hosts maintain on [`EditorUiState`] (system fonts plus imported fonts),
//! so native and web share the same detection logic.

use crate::font_catalog::{
    is_generic_or_system_font_alias, primary_concrete_font_family, split_font_family_stack,
};
use crate::{EditorState, EditorUiState};
use jian_ops_schema::font_plan::FontPlan;
use jian_ops_schema::node::PenNode;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct MissingFontEntry {
    pub family: String,
    pub run_count: u32,
    /// Set after a supply attempt whose file declared another family.
    pub mismatch_note: Option<String>,
    pub resolved: bool,
}

/// Hoverable controls of the missing-fonts modal and the shared row
/// component — cursor-move hover wash state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingFontsHover {
    ChooseFile(usize),
    RemoveImported(usize),
    Dismiss,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MissingFontsPrompt {
    pub entries: Vec<MissingFontEntry>,
}

fn family_available(family: &str, ui: &EditorUiState) -> bool {
    let family = family.trim();
    if is_generic_or_system_font_alias(family) {
        return true;
    }
    let matches = |candidate: &String| candidate.trim().eq_ignore_ascii_case(family);
    ui.imported_font_families.iter().any(matches)
        || ui.bundled_font_families.iter().any(matches)
        || ui.system_font_families.iter().any(matches)
}

fn family_stack_available(stack: &str, ui: &EditorUiState) -> bool {
    split_font_family_stack(stack)
        .iter()
        .any(|family| family_available(family, ui))
}

fn add_missing_stack(
    missing: &mut BTreeMap<String, MissingFontEntry>,
    stack: &str,
    run_count: u32,
    ui: &EditorUiState,
) {
    if stack.trim().is_empty() || family_stack_available(stack, ui) {
        return;
    }
    let Some(family) = primary_concrete_font_family(stack) else {
        return;
    };
    let key = family.to_ascii_lowercase();
    missing
        .entry(key)
        .and_modify(|entry| entry.run_count += run_count)
        .or_insert(MissingFontEntry {
            family,
            run_count,
            mismatch_note: None,
            resolved: false,
        });
}

/// Font-family stacks authored inside component-instance descendant overrides.
///
/// These values are not concrete `Text` nodes in the document tree, so hosts
/// that register font bytes must include this list in addition to walking
/// normal text nodes. Keeping the scanner shared with missing-font detection
/// prevents an override from being declared available without being loaded.
/// Resolve a `$variable` font-family stack to the family it names, so the
/// prompt never asks for a font literally called `$pc-font` (issue #278).
/// `None` when the ref does not resolve to a string.
fn resolved_stack(state: &EditorState, stack: &str) -> Option<String> {
    let theme = crate::variables_resolve::effective_theme(&state.doc, &BTreeMap::new());
    crate::variables_resolve::resolve_font_family_ref(stack, state.doc.variables.as_ref(), &theme)
}

pub fn component_override_font_family_stacks(state: &EditorState) -> Vec<String> {
    fn scan_json(value: &serde_json::Value, stacks: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(object) => {
                for (key, value) in object {
                    if key == "fontFamily" {
                        if let Some(family) = value.as_str() {
                            stacks.push(family.to_string());
                        }
                    } else {
                        scan_json(value, stacks);
                    }
                }
            }
            serde_json::Value::Array(values) => {
                for value in values {
                    scan_json(value, stacks);
                }
            }
            _ => {}
        }
    }

    fn scan_nodes(nodes: &[PenNode], stacks: &mut Vec<String>) {
        for node in nodes {
            if let PenNode::Ref(reference) = node {
                if let Some(descendants) = &reference.descendants {
                    for value in descendants.values() {
                        scan_json(value, stacks);
                    }
                }
            }
            if let Some(children) = crate::pen_node_ext::PenNodeExt::children(node) {
                scan_nodes(children, stacks);
            }
        }
    }

    let mut stacks = Vec::new();
    scan_nodes(&state.doc.children, &mut stacks);
    if let Some(pages) = &state.doc.pages {
        for page in pages {
            scan_nodes(&page.children, &mut stacks);
        }
    }
    stacks
}

/// Families of `icon_font` nodes painted from an icon *font* (Material
/// Symbols, Font Awesome, ...) rather than a built-in SVG catalog, with how
/// many nodes use each. Component-instance overrides of `iconFontFamily`
/// count too. These need the font installed or imported exactly like a
/// text font, so they join missing-font detection and the native
/// resolvable-family check; without the font each node paints the
/// "missing icon" box.
pub fn icon_font_families(state: &EditorState) -> Vec<(String, u32)> {
    fn add(families: &mut Vec<(String, u32)>, family: &str) {
        let family = family.trim();
        if jian_ops_schema::node::icon_font::is_svg_catalog_icon_family(Some(family)) {
            return;
        }
        match families
            .iter_mut()
            .find(|(known, _)| known.eq_ignore_ascii_case(family))
        {
            Some((_, count)) => *count += 1,
            None => families.push((family.to_string(), 1)),
        }
    }

    fn scan_json(value: &serde_json::Value, families: &mut Vec<(String, u32)>) {
        match value {
            serde_json::Value::Object(object) => {
                for (key, value) in object {
                    match value.as_str() {
                        Some(family) if key == "iconFontFamily" => add(families, family),
                        _ => scan_json(value, families),
                    }
                }
            }
            serde_json::Value::Array(values) => {
                for value in values {
                    scan_json(value, families);
                }
            }
            _ => {}
        }
    }

    fn scan_nodes(nodes: &[PenNode], families: &mut Vec<(String, u32)>) {
        for node in nodes {
            match node {
                PenNode::IconFont(icon) => {
                    if let Some(family) = icon.icon_font_family_needing_font() {
                        add(families, family);
                    }
                }
                PenNode::Ref(reference) => {
                    for value in reference.descendants.iter().flat_map(|d| d.values()) {
                        scan_json(value, families);
                    }
                }
                _ => {}
            }
            if let Some(children) = crate::pen_node_ext::PenNodeExt::children(node) {
                scan_nodes(children, families);
            }
        }
    }

    let mut families = Vec::new();
    scan_nodes(&state.doc.children, &mut families);
    for page in state.doc.pages.iter().flatten() {
        scan_nodes(&page.children, &mut families);
    }
    families
}

/// Every concrete family name authored by the document, including fallback
/// candidates and component-instance overrides.
///
/// Native hosts use this list to ask the same system font manager that paints
/// text whether a name is resolvable. A manager can resolve hidden, localized,
/// or legacy names that are absent from its enumerable family list, so raw
/// enumeration alone is not a reliable availability test.
pub fn document_concrete_font_families(state: &EditorState) -> Vec<String> {
    fn add_stack(families: &mut Vec<String>, stack: &str) {
        for family in split_font_family_stack(stack) {
            if !is_generic_or_system_font_alias(&family)
                && !families
                    .iter()
                    .any(|candidate| candidate.eq_ignore_ascii_case(&family))
            {
                families.push(family);
            }
        }
    }

    let plan = FontPlan::scan(&state.doc);
    let mut families = Vec::new();
    for (stack, _) in plan.families().filter(|(family, _)| !family.is_empty()) {
        if let Some(stack) = resolved_stack(state, stack) {
            add_stack(&mut families, &stack);
        }
    }
    for stack in component_override_font_family_stacks(state) {
        if let Some(stack) = resolved_stack(state, &stack) {
            add_stack(&mut families, &stack);
        }
    }
    for (family, _) in icon_font_families(state) {
        add_stack(&mut families, &family);
    }
    families
}

/// Diff the document's families against the current available-family snapshots.
///
/// Returns `None` when every family is available or system enumeration has not
/// finished yet. Hosts distinguish those cases through
/// `missing_fonts_pending_detect` and retry after enumeration completes.
pub fn detect_missing_fonts(state: &EditorState) -> Option<MissingFontsPrompt> {
    if !state.editor_ui.system_fonts_loaded {
        return None;
    }

    let plan = FontPlan::scan(&state.doc);
    let mut missing = BTreeMap::<String, MissingFontEntry>::new();
    for (stack, usage) in plan.families().filter(|(family, _)| !family.is_empty()) {
        if let Some(stack) = resolved_stack(state, stack) {
            add_missing_stack(&mut missing, &stack, usage.run_count, &state.editor_ui);
        }
    }
    for stack in component_override_font_family_stacks(state) {
        if let Some(stack) = resolved_stack(state, &stack) {
            add_missing_stack(&mut missing, &stack, 1, &state.editor_ui);
        }
    }
    for (family, count) in icon_font_families(state) {
        add_missing_stack(&mut missing, &family, count, &state.editor_ui);
    }
    let entries = missing.into_values().collect::<Vec<_>>();

    (!entries.is_empty()).then_some(MissingFontsPrompt { entries })
}

/// Re-check prompt entries against the current available-family snapshots.
///
/// Returns `true` when every row is resolved so the host can close the modal.
pub fn refresh_prompt(prompt: &mut MissingFontsPrompt, ui: &EditorUiState) -> bool {
    for entry in &mut prompt.entries {
        if !entry.resolved && family_available(&entry.family, ui) {
            entry.resolved = true;
            entry.mismatch_note = None;
        }
    }
    prompt.entries.iter().all(|entry| entry.resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_with_text(family: &str) -> EditorState {
        let doc: jian_ops_schema::PenDocument = serde_json::from_value(serde_json::json!({
            "version": "0.8.0",
            "children": [{
                "type": "text",
                "id": "t1",
                "name": "t",
                "x": 0,
                "y": 0,
                "width": 10,
                "height": 10,
                "content": "hi",
                "fontFamily": family
            }]
        }))
        .expect("document");
        EditorState::from_document(doc)
    }

    fn state_with_icons(icons: serde_json::Value) -> EditorState {
        let doc: jian_ops_schema::PenDocument = serde_json::from_value(serde_json::json!({
            "version": "0.8.0",
            "children": icons
        }))
        .expect("document");
        let mut state = EditorState::from_document(doc);
        state.editor_ui.system_fonts_loaded = true;
        state.editor_ui.system_font_families = std::sync::Arc::new(vec!["Arial".into()]);
        state
    }

    fn icon(id: &str, name: &str, family: &str) -> serde_json::Value {
        serde_json::json!({
            "type": "icon_font", "id": id, "iconFontName": name,
            "iconFontFamily": family, "width": 24, "height": 24,
            "fill": [{ "type": "solid", "color": "#0066FF" }]
        })
    }

    #[test]
    fn icon_font_families_are_detected_but_svg_catalogs_are_not() {
        let state = state_with_icons(serde_json::json!([
            icon("a", "home", "Material Symbols Rounded"),
            icon("b", "add_circle", "material symbols rounded"),
            icon("c", "house", "lucide"),
            icon("d", "sun", "feather"),
        ]));
        assert_eq!(
            icon_font_families(&state),
            vec![("Material Symbols Rounded".to_string(), 2)]
        );
        let prompt = detect_missing_fonts(&state).expect("icon font is missing");
        assert_eq!(prompt.entries.len(), 1);
        assert_eq!(prompt.entries[0].family, "Material Symbols Rounded");
        assert_eq!(prompt.entries[0].run_count, 2);
        assert_eq!(
            document_concrete_font_families(&state),
            vec!["Material Symbols Rounded".to_string()]
        );
    }

    #[test]
    fn imported_icon_font_satisfies_detection() {
        let mut state = state_with_icons(serde_json::json!([icon(
            "a",
            "home",
            "Material Symbols Rounded"
        )]));
        state.editor_ui.imported_font_families =
            std::sync::Arc::new(vec!["Material Symbols Rounded".into()]);
        assert!(detect_missing_fonts(&state).is_none());
    }

    #[test]
    fn lucide_only_documents_need_no_icon_font() {
        let state = state_with_icons(serde_json::json!([icon("a", "house", "lucide")]));
        assert!(icon_font_families(&state).is_empty());
        assert!(detect_missing_fonts(&state).is_none());
    }

    #[test]
    fn missing_family_is_detected_with_run_count() {
        let mut state = state_with_text("Katibeh");
        state.editor_ui.system_fonts_loaded = true;
        state.editor_ui.system_font_families = std::sync::Arc::new(vec!["Arial".into()]);

        let prompt = detect_missing_fonts(&state).expect("prompt");
        assert_eq!(prompt.entries.len(), 1);
        assert_eq!(prompt.entries[0].family, "Katibeh");
        assert!(prompt.entries[0].run_count >= 1);
    }

    #[test]
    fn variable_font_families_report_the_resolved_family() {
        let mut state = state_with_text("$pc-font");
        let mut vars = std::collections::BTreeMap::new();
        vars.insert(
            "pc-font".to_string(),
            serde_json::from_value(serde_json::json!({"type":"string","value":"Katibeh"}))
                .expect("variable"),
        );
        state.doc.variables = Some(vars);
        state.editor_ui.system_fonts_loaded = true;
        state.editor_ui.system_font_families = std::sync::Arc::new(vec!["Arial".into()]);

        let prompt = detect_missing_fonts(&state).expect("prompt");
        let families: Vec<&str> = prompt.entries.iter().map(|e| e.family.as_str()).collect();
        assert_eq!(families, vec!["Katibeh"]);
        assert_eq!(
            document_concrete_font_families(&state),
            vec!["Katibeh".to_string()]
        );
    }

    #[test]
    fn available_families_produce_no_prompt() {
        let mut state = state_with_text("Arial");
        state.editor_ui.system_fonts_loaded = true;
        state.editor_ui.system_font_families = std::sync::Arc::new(vec!["Arial".into()]);

        assert!(detect_missing_fonts(&state).is_none());
    }

    #[test]
    fn imported_families_count_as_available() {
        let mut state = state_with_text("Katibeh");
        state.editor_ui.system_fonts_loaded = true;
        state.editor_ui.imported_font_families = std::sync::Arc::new(vec!["Katibeh".into()]);

        assert!(detect_missing_fonts(&state).is_none());
    }

    #[test]
    fn distinct_yahei_ui_import_does_not_satisfy_plain_yahei() {
        let mut state = state_with_text("Microsoft YaHei");
        state.editor_ui.system_fonts_loaded = true;
        state.editor_ui.imported_font_families =
            std::sync::Arc::new(vec!["Microsoft YaHei UI".into()]);

        let prompt = detect_missing_fonts(&state).expect("the distinct face remains missing");
        assert_eq!(prompt.entries[0].family, "Microsoft YaHei");
    }

    #[test]
    fn family_matching_is_ascii_case_insensitive() {
        let mut state = state_with_text("kAtIbEh");
        state.editor_ui.system_fonts_loaded = true;
        state.editor_ui.system_font_families = std::sync::Arc::new(vec!["KATIBEH".into()]);

        assert!(detect_missing_fonts(&state).is_none());
    }

    #[test]
    fn css_stack_matches_each_quoted_candidate_case_insensitively() {
        let mut state = state_with_text(
            r#"Missing, ui-sans-serif, system-ui, -apple-system, "pInGfAnG sC", sans-serif"#,
        );
        state.editor_ui.system_fonts_loaded = true;
        state.editor_ui.system_font_families = std::sync::Arc::new(vec!["PingFang SC".into()]);

        assert!(detect_missing_fonts(&state).is_none());
    }

    #[test]
    fn document_families_include_concrete_fallbacks_without_generic_aliases() {
        let state =
            state_with_text(r#""Primary, Display", Microsoft YaHei, system-ui, sans-serif"#);

        assert_eq!(
            document_concrete_font_families(&state),
            vec!["Primary, Display", "Microsoft YaHei"]
        );
    }

    #[test]
    fn generic_and_platform_aliases_never_prompt_for_font_files() {
        for family in [
            "SANS-SERIF",
            "system-UI",
            "UI-SANS-SERIF",
            "-APPLE-SYSTEM",
            "BlinkMacSystemFont",
        ] {
            let mut state = state_with_text(family);
            state.editor_ui.system_fonts_loaded = true;
            assert!(detect_missing_fonts(&state).is_none(), "{family}");
        }
    }

    #[test]
    fn bundled_families_are_available_without_system_enumeration_entries() {
        let mut state = state_with_text("iNtEr");
        state.editor_ui.system_fonts_loaded = true;
        state.editor_ui.bundled_font_families =
            std::sync::Arc::new(vec!["INTER".to_string(), "Space Grotesk".to_string()]);
        assert!(state.editor_ui.system_font_families.is_empty());
        assert!(detect_missing_fonts(&state).is_none());
    }

    #[test]
    fn catalog_name_is_not_available_until_the_renderer_registers_it() {
        let mut state = state_with_text("Poppins");
        state.editor_ui.system_fonts_loaded = true;

        let prompt = detect_missing_fonts(&state).expect("not registered");
        assert_eq!(prompt.entries[0].family, "Poppins");
    }

    #[test]
    fn unavailable_stack_reports_only_its_primary_family() {
        let mut state = state_with_text(r#""Missing Display", "Missing Text""#);
        state.editor_ui.system_fonts_loaded = true;

        let prompt = detect_missing_fonts(&state).expect("prompt");
        assert_eq!(prompt.entries.len(), 1);
        assert_eq!(prompt.entries[0].family, "Missing Display");
    }

    #[test]
    fn ref_descendant_override_families_are_detected_case_insensitively() {
        let doc: jian_ops_schema::PenDocument = serde_json::from_value(serde_json::json!({
            "version": "1.0.0",
            "children": [{
                "type": "ref",
                "id": "instance",
                "ref": "component",
                "descendants": {
                    "label": {
                        "fontFamily": "Missing Override",
                        "content": [{"text": "Hi", "fontFamily": "AVAILABLE FONT"}]
                    }
                }
            }]
        }))
        .expect("document");
        let mut state = EditorState::from_document(doc);
        state.editor_ui.system_fonts_loaded = true;
        state.editor_ui.system_font_families = std::sync::Arc::new(vec!["available font".into()]);

        let prompt = detect_missing_fonts(&state).expect("missing override prompt");
        assert_eq!(prompt.entries.len(), 1);
        assert_eq!(prompt.entries[0].family, "Missing Override");
    }

    #[test]
    fn unloaded_system_fonts_defer_detection() {
        let state = state_with_text("Katibeh");
        assert!(
            detect_missing_fonts(&state).is_none(),
            "defer instead of reporting a false positive"
        );
    }

    #[test]
    fn refresh_marks_resolved_and_reports_all_done() {
        let mut prompt = MissingFontsPrompt {
            entries: vec![MissingFontEntry {
                family: "Katibeh".into(),
                run_count: 3,
                mismatch_note: Some("wrong family".into()),
                resolved: false,
            }],
        };
        let ui = EditorUiState {
            imported_font_families: std::sync::Arc::new(vec!["Katibeh".into()]),
            ..EditorUiState::default()
        };

        assert!(refresh_prompt(&mut prompt, &ui), "all rows resolved");
        assert!(prompt.entries[0].resolved);
        assert_eq!(prompt.entries[0].mismatch_note, None);
    }

    #[test]
    fn refresh_keeps_unavailable_rows_unresolved() {
        let mut prompt = MissingFontsPrompt {
            entries: vec![MissingFontEntry {
                family: "Katibeh".into(),
                run_count: 1,
                mismatch_note: None,
                resolved: false,
            }],
        };

        assert!(!refresh_prompt(&mut prompt, &EditorUiState::default()));
        assert!(!prompt.entries[0].resolved);
    }
}

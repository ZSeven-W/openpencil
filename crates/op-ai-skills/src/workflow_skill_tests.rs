//! The design workflow skill is the single source of truth for external
//! agents (#296). Every agent plugin ships a copy as
//! `references/workflow.md`; these tests keep the copies identical to the
//! embedded skill so the hosts cannot drift apart again.

use std::path::Path;

use crate::loader::get_skill_by_name;
use crate::types::Phase;

const SKILL: &str = "openpencil-design-workflow";
const PLUGINS: [&str; 5] = ["codex", "qoder", "doubao", "qwenwork", "workbuddy"];

fn plugin_skill_dir(plugin: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packages")
        .join(format!("op-{plugin}"))
        .join("plugins/openpencil/skills/openpencil-design")
}

#[test]
fn workflow_skill_is_embedded_and_exportable() {
    let skill = get_skill_by_name(SKILL).expect("workflow skill is embedded");
    assert_eq!(skill.meta.phase, vec![Phase::Planning]);
    for stage in 0..=8 {
        assert!(
            skill.content.contains(&format!("| {stage} ")),
            "stage {stage} is missing from the stage table"
        );
    }
    assert!(skill.content.contains("Workflow version 1"));
}

#[test]
fn workflow_skill_never_reaches_built_in_prompts() {
    // Only `op skill:export` and the plugin copies carry it: the built-in
    // agent has its own phased prompts, and no caller sets this flag.
    let skill = get_skill_by_name(SKILL).expect("workflow skill is embedded");
    assert_eq!(
        skill.meta.trigger,
        crate::types::SkillTrigger::Flags(vec!["externalAgentWorkflow".into()])
    );
}

#[test]
fn every_plugin_ships_the_same_workflow() {
    let skill = get_skill_by_name(SKILL).expect("workflow skill is embedded");
    let expected = format!("{}\n", skill.content.trim());
    for plugin in PLUGINS {
        let dir = plugin_skill_dir(plugin);
        let copy = std::fs::read_to_string(dir.join("references/workflow.md"))
            .unwrap_or_else(|e| panic!("op-{plugin} has no workflow copy: {e}"))
            .replace("\r\n", "\n");
        assert_eq!(
            copy, expected,
            "op-{plugin}'s references/workflow.md differs from \
             crates/op-ai-skills/skills/knowledge/design-workflow.md"
        );
        let skill_md = std::fs::read_to_string(dir.join("SKILL.md"))
            .unwrap_or_else(|e| panic!("op-{plugin} has no SKILL.md: {e}"));
        assert!(
            skill_md.contains("](references/workflow.md)"),
            "op-{plugin}'s SKILL.md must point at the workflow"
        );
    }
}

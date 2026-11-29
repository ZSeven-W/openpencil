#![recursion_limit = "256"]

//! `op-orchestrator` — S3a 设计编排器(单屏顺序骨架)。
//!
//! 把 TS `apps/web/src/services/ai/orchestrator.ts` 的阶段 1-4
//! 单屏路径补回 Rust。副作用只走 [`DocSink`] / [`LlmClient`] 两个
//! trait,核心逻辑全是纯函数,不依赖 winit/casement/agent。
//!
//! Plan B 提供"零件"(类型 + intent/plan/parse/normalize/variables);
//! Plan C 在 `run` 模块接出四阶段主轴。

pub mod agent_identity;
pub mod compact_prompt;
pub mod compact_skills;
pub mod dashboard_columns;
pub mod deck_echo;
pub mod design_md_policy;
// (run_dashboard / scaffold_dashboard removed: dashboards flow through the
//  generic sequential path; dashboard_columns keeps only normalizer predicates.)
mod chrome_copy_context;
pub mod design_system;
pub mod design_type;
pub mod image_fallback_policy;
mod initial_binding_check;
pub mod intent;
pub mod map_placeholder;
pub mod map_templates;
mod mobile_action_bar;
mod mobile_action_bar_plan;
pub(crate) mod mobile_content_rail;
mod mobile_reflow;
pub mod model_profile;
pub mod plan_palette;
mod plan_shared_context;
// Public (was pub(crate)) so `op-host-services` can reuse the drift detector
// for `finalize_design`'s advisories — services → orchestrator is the
// existing dependency direction (DS P2-a item ③).
pub mod orchestration_self_check;
pub mod palette_harmonize;
pub mod parse;
pub mod plan;
pub mod plan_coverage;
mod plan_coverage_append;
mod plan_coverage_core;
mod plan_coverage_extract;
mod plan_coverage_quoted;
mod plan_coverage_text;
mod plan_fallback_brief;
mod plan_fallback_card;
mod plan_fallback_mobile;
mod plan_fallback_screens;
mod plan_fresh;
mod plan_fresh_recovery;
pub mod plan_normalize;
pub mod plan_repair;
pub mod program_gen;
pub mod reference_intent;
pub mod reference_skeleton;
mod request_dimensions;
mod resolved_style_prompt;
pub mod retry;
pub mod script_gen;
mod scroll_intent;
pub mod semantic_palette;
pub mod stub_providers;
pub mod style_guide_context;
mod table_filter_contract;
pub mod timeouts;
pub mod timing_log;
pub mod types;
pub mod validation;
pub mod validation_config;
pub mod validation_dump;
pub mod validation_fixes;
pub(crate) mod validation_fixes_b3;
mod variable_binding;
pub use variable_binding::bind_exact_color_variables;
pub mod variables;

pub(crate) mod abandoned_duplicate_roots;
pub mod app_shell;
pub mod append;
pub(crate) mod avatar_repair;
#[cfg(test)]
mod avatar_repair_tests;
/// Public (like `orchestration_self_check`) so `op-host-services` can reuse
/// the trailing-void scan for `finalize_design`'s advisories (DS P2-b item C).
pub mod board_trailing_void;
#[cfg(test)]
mod brand_kit_binding_tests;
pub(crate) mod chip_label_adopt;
pub(crate) mod chip_repair;
pub mod cleanup;
#[cfg(test)]
mod cleanup_fixed_mobile_viewport_tests;
#[path = "cleanup_image_fallback.rs"]
mod cleanup_image_fallback;
mod clipped_media_strip;
/// Cheap image-slot materialization for hosts that apply one MCP write at a
/// time. The whole-document cleanup driver uses the same underlying pass.
pub mod cleanup_image_slots {
    use crate::types::DocSink;
    use op_editor_core::{EditorCommand, EditorState, PenNodeExt};

    /// Convert childless frame/rectangle nodes with an empty image fill into
    /// real image nodes across the active page.
    pub fn materialize_empty_image_fill_slots(state: &mut EditorState) -> bool {
        let root_ids: Vec<String> = state
            .active_children()
            .iter()
            .map(|node| node.id_str().to_string())
            .collect();
        let mut sink = EditorStateSink { state };
        root_ids.into_iter().fold(false, |changed, root_id| {
            let root_changed =
                crate::cleanup::cleanup_image_slots::materialize_empty_image_fill_slots(
                    &mut sink, &root_id,
                );
            changed || root_changed
        })
    }

    struct EditorStateSink<'a> {
        state: &'a mut EditorState,
    }

    impl DocSink for EditorStateSink<'_> {
        fn state(&self) -> &EditorState {
            self.state
        }

        fn apply(&mut self, command: EditorCommand) -> bool {
            self.state.apply(command)
        }

        fn begin_undo_batch(&mut self) {}

        fn end_undo_batch(&mut self) {}
    }
}
pub(crate) mod cleanup_layout;
pub(crate) mod cleanup_typography;
pub mod concurrent;
mod first_viewport;
pub mod geometry_validation;
pub(crate) mod hero_bleed;
pub mod interaction_integrity;
pub mod loop_finalize;
mod loop_finalize_palette;
pub(crate) mod map_viewport;
pub mod nav_issues;
mod navigation_interaction;
pub mod output_language;
pub mod prompt;
pub mod quality_audit;
pub mod radial_repair;
pub(crate) mod radio_segment_repair;
pub mod repair_record;
pub mod repair_scope;
pub mod repair_summary;
pub mod repair_tier;
pub mod retry_subtask;
pub(crate) mod ring_repair;
pub mod role_defaults;
pub mod role_infer;
pub(crate) mod role_layout_post_pass;
pub mod role_post_pass;
pub(crate) mod root_section_gap;
pub mod run;
mod run_salvage_feedback;
pub mod scaffold;
pub(crate) mod scaffold_right_rail;
pub mod screen_groups;
pub(crate) mod section_headline;
pub(crate) mod section_shell_fill_repair;
pub(crate) mod sidebar_archetype;
mod source_copy;
mod source_facts;
pub mod spacing_repair;
pub mod spawn_concurrent;
pub(crate) mod spread_screen_roots;
pub(crate) mod square_ring_repair;
pub(crate) mod stacked_text_repair;
pub mod stub_repair;
pub mod subagent;
pub(crate) mod subagent_self_check;
pub mod subtask_completeness;
pub mod table_repair;
pub mod template_provenance;
pub(crate) mod text_contrast_repair;
pub(crate) mod text_effect_overlay;
pub use text_contrast_repair::repair_photo_caption_for_image;
pub mod tree_heuristics;
pub mod unfilled_screens;
pub(crate) mod unify_shared_nav;
pub(crate) mod unify_shared_status_bar;
pub mod variants;
pub mod variants_run;
pub mod wire_screen_navigation;

#[cfg(test)]
mod cleanup_media_strip_tests;
#[cfg(test)]
mod cleanup_mobile_chrome_nav_wrapper_tests;
#[cfg(test)]
mod cleanup_mobile_reflow_tests;
#[cfg(test)]
mod cleanup_scroller_preservation_tests;
#[cfg(test)]
mod geometry_bottom_gap_tests;
#[cfg(test)]
mod geometry_chip_tests;
#[cfg(test)]
mod geometry_root_containment_tests;
#[cfg(test)]
mod mobile_content_rail_tests;
#[cfg(test)]
mod prompt_resolved_style_tests;
#[cfg(test)]
mod radial_extended_preinsert_tests;
#[cfg(test)]
mod radial_preinsert_tests;
#[cfg(test)]
mod radial_stub_tests;
#[cfg(test)]
mod run_retry_feedback_tests;
#[cfg(test)]
mod shadcn_vocabulary_tests;
#[cfg(test)]
mod sidebar_archetype_tests;
#[cfg(test)]
mod test_support;

pub use compact_prompt::{build_compact_planning_prompt, CompactPlanningPrompt};
pub use deck_echo::DeckEcho;
pub use design_md_policy::{
    build_design_md_style_policy, guess_neutral_background_from_theme, infer_design_md_background,
};
pub use design_system::{
    default_design_system, design_system_to_prompt_context, design_system_to_seed_commands,
    generate_design_system, parse_design_system, DesignSystem, Spacing, Typography,
};
pub use design_type::{
    classify_root_form, classify_root_form_node, classify_root_form_value, detect_design_type,
    DesignForm, DesignType, DesignTypePreset,
};
pub use image_fallback_policy::{
    apply_image_fallback_policy_to_state, icon_name_for_query, image_fallback_policy,
    ImageFallbackBranch, ImageFallbackPatch, ResolvedRect,
    SEARCH_FAILED_PLACEHOLDER_SRC as IMAGE_SEARCH_FAILED_PLACEHOLDER_SRC,
};
pub use intent::classify_intent;
pub use loop_finalize::{
    apply_loop_finalize, apply_loop_finalize_counted, record_loop_finalize_counted,
    RecordLoopFinalizeError, RecordedLoopFinalize,
};
pub use mobile_reflow::repair_mobile_trailing_nav_reflow;
pub use model_profile::{
    accepts_thinking_body_field, is_acp_capability_marker, reasoning_wire_control,
    resolve_model_profile, ModelProfile, ModelTier, ReasoningWireControl,
};
pub use prompt::build_orchestrator_prompt;
pub use reference_intent::{detect_reference_intent, has_reference_trigger, ReferenceIntent};
pub use reference_skeleton::ReferenceSkeleton;
pub use repair_record::RepairRecord;
pub use repair_scope::finalize_authored_import;
pub use repair_summary::{CheckCategory, RepairSummary};
pub use repair_tier::{RepairTier, RepairTierPolicy, TieredPass};
pub use run::Orchestrator;
pub use spawn_concurrent::{run_spawned_agents_concurrent, SpawnAgentResult, SpawnAgentSpec};
pub use stub_providers::{
    SkippedPreValidator, SkippedScreenshotProvider, SkippedVisionLlmClient,
    SkippedVisualRefProvider,
};
pub use template_provenance::{template_provenance, TemplateEvidence, TemplateProvenance};
pub use types::*;
pub use validation::{run_post_generation_validation, ValidationSummary};

#[cfg(test)]
pub(crate) mod agent_indicator_test_support {
    use std::sync::{LazyLock, Mutex, MutexGuard};

    static LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

    pub(crate) fn lock() -> MutexGuard<'static, ()> {
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
#[path = "card_routing_tests.rs"]
mod card_routing_tests;

mod generated_stepper_check;
mod interaction_handoff;
#[cfg(test)]
mod interaction_recipe_tests;
#[cfg(test)]
mod interactivity_corpus_runtime_tests;
#[cfg(all(test, feature = "jian-text-measure"))]
mod jian_text_measure_tests;

//! OpenPencil headless host services — the GUI-free host backend.
//!
//! Everything the host does that doesn't need a window: the in-memory
//! `.op` document daemon (whole-document REST sync + SSE for the browser
//! `op-host-web` shell + external MCP/CLI clients), the stdio + HTTP MCP
//! servers, the AI chat providers + design orchestration, server-side
//! PNG/JPEG/WEBP/SVG/PDF export (pure-Rust wgpu + krilla), document/settings
//! persistence, and model/provider discovery. It links NO winit / muda /
//! desktop accesskit adapters — the desktop GUI stack stays in
//! `op-host-native` / `op-host-desktop`.
//!
//! Both hosts depend on this crate: `op-host-desktop` embeds it for its
//! own `--serve-web` / MCP / chat / export, and the thin
//! `op-host-web-server` binary is just an argv dispatcher over it.
//!
//! Modules were migrated here out of `op-host-desktop` over Phases 2–5 of
//! the extraction (plan:
//! `openpencil-docs/superpowers/plans/2026-06-19-op-web-daemon-extraction.md`).

// Migrated headless modules (Phases 2-5), kept alphabetical.
pub mod acp_agent_probe_host;
pub mod ai_proxy;
pub mod ai_proxy_error;
pub mod brand_extract;
pub mod builtin_model_discovery;
pub mod chat_agent_loop;
pub mod chat_attachment;
#[cfg(test)]
mod chat_avatar_modify_tests;
pub mod chat_builtin_http;
mod chat_builtin_http_wire;
pub mod chat_canvas_tools;
pub mod chat_claude;
pub mod chat_copilot;
pub mod chat_grok_stream;
pub mod chat_http_server;
pub mod chat_intent;
pub mod chat_provider_llm;
pub mod chat_runtime;
pub mod chat_spawn;
pub mod chat_subprocess;
mod chat_subprocess_antigravity_log;
mod chat_subprocess_claude_stream;
mod chat_subprocess_dsh;
mod chat_subprocess_exit;
mod chat_subprocess_kimi;
mod chat_subprocess_lifecycle;
mod chat_subprocess_parse;
pub mod chat_subprocess_quirks;
mod chat_subprocess_safety;
pub mod chat_system_prompt;
pub mod cli_model_discovery;
pub mod cli_modes;
pub mod cli_probe_error;
mod cli_probe_support;
pub mod cli_provider_probe;
mod cli_resolver_windows;
pub(crate) mod collab_avatar_proxy;
pub mod collab_blocking;
mod copilot_sdk_probe;
#[cfg(test)]
mod design_agent_reflow_tests;
#[cfg(test)]
mod design_agent_tool_result_tests;
pub mod design_agent_tools;
pub mod design_context;
pub(crate) mod design_md_evidence;
mod design_md_evidence_appendix;
mod design_md_evidence_error;
mod design_md_evidence_normalize;
mod design_md_evidence_roles;
pub mod design_md_llm;
pub mod design_md_llm_error;
pub mod design_session;
pub mod design_variants;
pub mod doc_io;
pub mod export;
pub mod export_batch;
pub mod export_html;
mod export_html_structured;
mod export_html_template;
pub mod export_hyperframes;
pub mod export_pdf;
pub mod export_pptx;
pub mod export_share;
mod export_share_chrome;
mod export_share_sanitize;
mod export_share_template;
mod figma_convert;
mod figma_convert_error;
pub mod generator_run_route;
pub mod hosted_models;
pub mod hub_auth_client;
pub mod hub_auth_error;
pub mod image_relevance_judge;
mod import_html_url;
pub mod import_html_url_error;
pub mod kimi_model_catalog;
pub mod loop_blocker_ledger;
pub mod mcp_live;
pub mod mcp_serve;
pub mod model_catalog_refresh;
pub mod model_discovery;
mod model_probe;
pub mod pre_validator;
#[cfg(all(test, not(target_os = "windows")))]
mod preview_carousel_capture_tests;
#[cfg(all(test, not(target_os = "windows")))]
mod preview_local_paging_capture_tests;
#[cfg(all(test, not(target_os = "windows")))]
mod preview_mobile_bounds_capture_tests;
#[cfg(all(test, not(target_os = "windows")))]
mod preview_table_filter_capture_tests;
pub mod profile_avatar_fetch;
mod provider_dial;
pub mod provider_probe;
pub mod provider_probe_host;
pub mod provider_probe_models;
pub mod public_https_client;
pub mod quality_credential;
pub mod reference_context;
pub mod reference_context_error;
#[cfg(all(test, not(target_os = "windows")))]
mod retained_mobile_detail_flow_tests;
pub mod run_quality;
pub mod site_import;
pub mod site_import_error;
pub mod site_import_route;
#[cfg(all(test, not(target_os = "windows")))]
mod table_snapshot_export_tests;
#[cfg(test)]
pub(crate) mod test_support;
// Settings persistence moved to op-editor-host-core (feature `settings-io`)
// so the mobile FFI hosts share the exact desktop load/save path; these
// re-exports keep every `op_host_services::settings_io*` import stable.
pub use op_editor_host_core::settings_io;
pub use op_editor_host_core::settings_io_error;
pub mod user_scene_template_store;
pub mod validation_providers;
pub(crate) mod web_auth;
pub mod web_canvas_server;
pub mod web_canvas_server_error;
pub mod web_chat_standard;
pub mod web_credential_policy;
pub mod web_credentials;
pub mod web_credentials_error;
pub mod web_font_subset;
pub mod web_image_generate;
pub mod web_image_search;
pub mod web_static;
pub mod zode_import;

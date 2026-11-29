//! OpenPencil web host — pure-Rust WebGPU / WebGL2 web bundle entry.
//!
//! Two build profiles (both ZERO Skia, ZERO CanvasKit):
//! * `default` (`web` + `wgpu-backend`) — the production web editor shell:
//!   renders the full OpenPencil editor through [`wgpu_backend::WgpuWebBackend`]
//!   (`jian-gpu` + `jian-render` + `jian-text` + `jian-a11y`) via
//!   [`web_shell::mount_web`] (plus compatibility alias `mount_ck`).
//! * `wgpu-backend` alone (`--no-default-features --features wgpu-backend`) —
//!   lightweight pure-Rust GPU renderer consumed by `op-web-sdk` and standalone
//!   `mount_wgpu` mounts without bundling editor chrome / codegen / Figma IO.

// Spatially-positioned ARIA DOM mirror (#57). Pure accesskit + web_sys.
pub mod a11y_dom;
pub mod event;
pub mod renderer_kind;
#[cfg(feature = "web")]
pub mod web_shell;
#[cfg(feature = "wgpu-backend")]
pub mod wgpu_backend;

#[cfg(test)]
mod image_decode_queue;
mod ime_input;
#[cfg(feature = "web")]
mod listener;
#[cfg(feature = "web")]
mod widget_host;
#[cfg(feature = "web")]
pub use widget_host::WidgetHost;
// Backend-agnostic seam driving `ShellInner` from chat / live-sync / codegen / file-IO.
#[cfg(feature = "web")]
mod agent_indicator_sync;
#[cfg(feature = "web")]
mod codegen_bundle;
#[cfg(feature = "web")]
mod codegen_host;
#[cfg(feature = "web")]
mod codegen_web;
#[cfg(feature = "web")]
mod collab_sync;
mod daemon_base;
#[cfg(feature = "web")]
mod document_json;
#[cfg(feature = "web")]
mod dom_io;
#[cfg(feature = "web")]
mod figma_temp_writer;
#[cfg(feature = "web")]
mod file_actions;
#[cfg(feature = "web")]
pub mod identity_epoch;
mod live_sync;
#[cfg(feature = "web")]
mod live_sync_glue;
#[cfg(feature = "web")]
mod live_sync_recovery;
mod preview_pump;
#[cfg(all(test, feature = "web"))]
mod prompt_center_file_actions_tests;
#[cfg(feature = "web")]
mod repaint_ctx;
#[cfg(feature = "web")]
mod tooltip_pump;
#[cfg(feature = "web")]
mod video_overlay;
#[cfg(feature = "web")]
mod web_auth_sync;
#[cfg(feature = "web")]
mod web_mcp_tokens;
#[cfg(feature = "web")]
pub use figma_temp_writer::FigmaTempWriter;
#[cfg(feature = "web")]
mod bundled_fonts_web;
#[cfg(feature = "web")]
mod collab_avatar_fetch;
#[cfg(feature = "web")]
mod figma_temp_bridge;
#[cfg(feature = "web")]
mod font_meta;
#[cfg(feature = "web")]
mod font_store_idb;
#[cfg(feature = "web")]
mod iconify_web;
#[cfg(feature = "web")]
mod preview_host;
#[cfg(feature = "web")]
mod raf_pump;
#[cfg(feature = "web")]
mod repaint_coalescer;
#[cfg(feature = "web")]
mod studio_web;
#[cfg(feature = "web")]
mod studio_web_site_import;
#[cfg(feature = "web")]
mod theme_preset_io;
#[cfg(feature = "web")]
mod vf_normalize;
#[cfg(feature = "web")]
mod vscode_bridge;
#[cfg(all(test, feature = "web"))]
#[allow(dead_code)]
mod web_acp_connect;
#[cfg(feature = "web")]
mod web_ai_credentials;
#[cfg(feature = "web")]
mod web_ai_transport;
#[cfg(feature = "web")]
mod web_asset_fetch;
#[cfg(feature = "web")]
mod web_builtin_model_discovery;
#[cfg(feature = "web")]
mod web_chat;
#[cfg(feature = "web")]
mod web_clipboard;
#[cfg(feature = "web")]
mod web_credential_sync;
#[cfg(feature = "web")]
mod web_design_md;
#[cfg(feature = "web")]
mod web_fonts;
#[cfg(feature = "web")]
mod web_generator_cache;
#[cfg(feature = "web")]
mod web_generator_runner;
#[cfg(feature = "web")]
mod web_image_panel;
#[cfg(feature = "web")]
mod web_model_catalog;
#[cfg(feature = "web")]
mod web_settings;
#[cfg(feature = "web")]
mod web_storage;
#[cfg(feature = "web")]
mod web_style_import;

#[cfg(not(feature = "web"))]
use wasm_bindgen::prelude::*;

/// Minimal stub shell for non-`web` compile-check builds.
#[cfg(not(feature = "web"))]
#[wasm_bindgen]
pub struct WebShell {}

/// Minimal stub mount for non-`web` builds; production editor builds use
/// [`web_shell::mount_web`] (and standalone minimal mounts use `wgpu_backend::mount_wgpu`).
#[cfg(not(feature = "web"))]
#[wasm_bindgen]
pub fn mount(canvas_id: &str) -> Result<WebShell, JsValue> {
    use wasm_bindgen::JsCast;
    use web_sys::HtmlCanvasElement;

    console_error_panic_hook::set_once();

    let window = web_sys::window().ok_or_else(|| JsValue::from_str("mount: window unavailable"))?;
    let document = window
        .document()
        .ok_or_else(|| JsValue::from_str("mount: document unavailable"))?;
    let element = document
        .get_element_by_id(canvas_id)
        .ok_or_else(|| JsValue::from_str(&format!("mount: canvas '{canvas_id}' not found")))?;
    let _canvas = element
        .dyn_into::<HtmlCanvasElement>()
        .map_err(|_| JsValue::from_str("mount: target element is not <canvas>"))?;

    Ok(WebShell {})
}

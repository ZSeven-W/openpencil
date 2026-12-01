//! OpenPencil read-only web embedding SDK. Parses a `.op` document and
//! renders it to a `<canvas>` via pure-Rust `wgpu` (WebGPU primary + WebGL2
//! fallback, zero CanvasKit / zero Skia), with pan/zoom navigation, read-only
//! snapshots, and SVG export. No editing.
mod dirty_state;
mod document;
pub mod error;
mod export;
mod navigation;
#[cfg(feature = "wgpu-backend")]
mod render;
pub mod renderer_kind;
mod scene;
mod snapshot;
mod viewer_host;

use op_editor_core::Viewport as DocViewport;
use wasm_bindgen::prelude::*;

/// Read-only viewer handle. Owns the parsed document + paint scene.
#[wasm_bindgen]
pub struct Viewer {
    /// Parsed canonical `.op` document; `None` until `load` is called.
    doc: Option<jian_ops_schema::PenDocument>,
    /// Index of the currently visible page (0-based).
    active_page: usize,
    /// Whether the loaded document should use its authored parent-local
    /// geometry instead of running flex layout again.
    preserve_authored_geometry: bool,
    /// Paint-only layout scene built from the loaded document.
    /// `None` until a document is loaded and `rebuild_scene` runs.
    scene: Option<op_editor_ui::layout_scene::LayoutScene>,
    /// Current pan/zoom state. Defaults to identity (origin pan, 100% zoom).
    /// Mutated by `set_viewport`, `zoom_to_fit`, and `forward_wheel`.
    viewport: DocViewport,
    /// Configured renderer preference (`?renderer=wgpu|ck`, defaults to `CanvasKit`).
    renderer_kind: renderer_kind::WebRendererKind,
}

#[wasm_bindgen]
impl Viewer {
    /// Construct an empty viewer (no document loaded yet).
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        // Before any layout: text the browser paints (fonts the viewer never
        // registered) must be sized by the browser too, or its box collapses.
        #[cfg(all(target_arch = "wasm32", feature = "wgpu-backend"))]
        op_host_web::wgpu_backend::install_browser_aware_layout_measure();
        Viewer {
            doc: None,
            active_page: 0,
            preserve_authored_geometry: false,
            scene: None,
            viewport: DocViewport::IDENTITY,
            renderer_kind: renderer_kind::WebRendererKind::default_for_build(),
        }
    }

    /// Configure the requested renderer backend (`"ck"`, `"canvaskit"`, or `"wgpu"`).
    pub fn set_renderer(&mut self, renderer: &str) -> Result<(), JsValue> {
        let parsed = renderer_kind::WebRendererKind::parse(renderer)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        self.renderer_kind = parsed;
        Ok(())
    }

    /// Select the viewer renderer from a URL query string (e.g. `"?renderer=wgpu"`)
    /// and return the effective active renderer token (`"ck"` or `"wgpu"`).
    pub fn select_renderer_from_query(&mut self, query: &str) -> String {
        let resolution = renderer_kind::WebRendererKind::from_query_string(query);
        self.renderer_kind = resolution.requested;
        resolution.active.as_str().to_string()
    }

    /// Return the effective active renderer token (`"ck"` or `"wgpu"`) for this viewer.
    pub fn renderer(&self) -> String {
        self.renderer_resolution().active.as_str().to_string()
    }

    /// Parse a canonical `.op` JSON string and render. Wraps `load` for JS.
    pub fn load_str(&mut self, src: &str) -> Result<(), JsValue> {
        self.load(src)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }
}

impl Viewer {
    /// Resolve the viewer's configured renderer against compile-time backend support.
    pub fn renderer_resolution(&self) -> renderer_kind::WebRendererResolution {
        self.renderer_kind.resolve()
    }
}

impl Default for Viewer {
    fn default() -> Self {
        Self::new()
    }
}

/// Test-only helpers — not part of the wasm public surface.
#[cfg(test)]
impl Viewer {
    /// Construct an empty viewer for in-crate tests. Identical to `new()`;
    /// kept as a named alias so test call sites don't need `Default::default()`.
    pub(crate) fn placeholder() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod scaffold_tests {
    #[test]
    fn viewer_placeholder_constructs() {
        let _v = super::Viewer::placeholder();
    }
}

#[cfg(test)]
mod dirty_state_tests;

#[cfg(test)]
mod document_tests;

#[cfg(test)]
mod scene_tests;

#[cfg(test)]
mod navigation_tests;

#[cfg(test)]
mod export_tests;

#[cfg(test)]
mod snapshot_tests;

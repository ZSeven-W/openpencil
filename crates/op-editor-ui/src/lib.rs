//! OpenPencil editor UI — platform-agnostic widget facade.
//!
//! Extracted out of `openpencil-shell-core` in the Phase 7 strangler
//! reorg. This crate must compile on `wasm32-unknown-unknown` — desktop
//! windowing (`winit` / `accesskit_*` / `wgpu` swapchain) lives in
//! `op-host-native` / `op-host-desktop`; browser DOM / WebGPU bindings live
//! in `op-host-web`.
//!
//! Modules:
//! - [`widgets`] — the `Widget` facade trait, render primitives, the
//!   editor-UI compositions (`LayerPanel` / `PropertyPanel` / `Toolbar`
//!   / `TopBar` / settings modal / pickers), the `CanvasViewport`
//!   center canvas, the lucide icon glyph drawer, and `editor_state_ext`
//!   (theme / translation derivations over `EditorUiState`).
//! - [`image_runtime`] — host-facing encoded-image cache and decode-queue
//!   handoff used by native and web renderers.
//! - [`theme`] — shadcn-dark palette tokens.
//! - [`layout_scene`] / [`layout_scene_hit`] — a paint-only,
//!   layout-resolved render scene + its hit-test (input path).
//! - [`scene_vars`] — paint-time design-variable aggregation consumed
//!   by the `LayoutScene` scene builder.
//!
//! The `Color` / `Point2D` / `Rect` / `RenderBackend` / `TextLayout`
//! facade comes from `op_editor_core::render_backend`; gesture / event
//! types come from `jian_core::gesture`. Both are re-exported at the
//! crate root so widget code can use the short `crate::Color` form.

// i18n string tables — re-exported as `i18n` so `crate::i18n::translate`
// paths inside the widgets keep resolving.
pub use op_i18n as i18n;

/// User-visible product name — window titles, the accessibility root
/// label, and the desktop file-dialog filter all read this one const.
pub const PRODUCT_NAME: &str = "OpenPencil";

// The wasm-clean RenderBackend trait + facade types live in
// op-editor-core; re-exported as `render_backend` and at the crate root.
pub use op_editor_core::render_backend;

pub mod accessibility;
pub mod accessibility_canvas;
pub mod accessibility_regions;
pub mod collab_avatar_runtime;
pub mod density;
mod discard_draws;
pub mod font_catalog;
pub mod image_runtime;
pub mod kit_panels;
pub mod preview_assets;
// The render scene now lives in the `jian-scene` crate and `scene_vars` in
// op-editor-core. Re-exported here so existing consumer paths keep resolving
// (`op_editor_ui::layout_scene::*` / `::layout_scene_hit::*` / `::scene_vars::*`),
// including the dirty host crates that must not be edited.
pub use jian_scene::{layout_scene, layout_scene_hit};
pub use op_editor_core::scene_vars;
pub mod scene_bounds;
pub mod shader_clock;
pub mod svg_export;
pub mod theme;
pub mod util;
// Legacy custom-painted widgets still call `jian_widgets::centered_text_baseline_y`
// until Wave 5b migrates them onto `jian-kit` / `TextBox`.
#[allow(deprecated)]
pub mod widgets;

// Re-export the primary API for the hosts / widgets / tests.
pub use density::{Density, DensityMetrics, UiPreferences};
pub use layout_scene::{SceneTextAlign, SceneTextVerticalAlign};
pub use op_editor_core::render_backend::{
    Color, GlassRefraction, ImageAdjustments, ImageBlendMode, ImageDrawMode, Point2D, Rect,
    RenderBackend, TextBaselineRequest, TextLayout,
};
pub use theme::{FocusRingTokens, Theme};
// Brand-logo catalog registration, surfaced at the crate root so non-widget
// host code (the web brand-catalog fetcher) can install the runtime-loaded
// catalog without importing the boundary-restricted `widgets` facade.
pub use widgets::icon_catalog::{
    brand_catalog_loaded, core_catalog_loaded, set_brand_catalog, set_core_catalog,
    ICONIFY_BRANDS_ROUTE, ICONIFY_CORE_ROUTE,
};

/// Re-exports of Jian gesture / event types so widget code can use the
/// canonical Jian types directly via the short `crate::` form.
pub use jian_core::gesture::{
    FocusEvent, ImeEvent, ImeKind, KeyCode, KeyEvent, KeyLocation, KeyState, KeyValue, Modifiers,
    MouseButtons, NamedKey, PointerEvent, PointerId, PointerKind, PointerPhase, ScrollMode,
    WheelEvent,
};

#[cfg(test)]
pub(crate) mod agent_indicator_test_support {
    use std::sync::{LazyLock, Mutex, MutexGuard};

    static LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

    pub(crate) fn lock() -> MutexGuard<'static, ()> {
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }
}

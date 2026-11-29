//! Pure-Rust WebGPU / WebGL2 full editor web shell (`web_shell`).
//!
//! Replaces the retired CanvasKit JS/WASM bridge (`op_ck_bridge.js`) with
//! [`crate::wgpu_backend::WgpuWebBackend`] (`jian-gpu` + `jian-render` +
//! `jian-text` + `jian-a11y`), driving the shared [`crate::widget_host::WidgetHost`]
//! through the same [`op_editor_ui::RenderBackend`] trait the desktop, mobile,
//! and HarmonyOS NEXT hosts use.
//!
//! Spine module; sibling modules live under `web_shell/`:
//!
//! * `inner`          — `ShellInner` live editor state + `RepaintContext` + bootstrap reset
//! * `mount`          — `mount_web` full editor bootstrap & DOM lifecycle
//! * `mount_pointer`  — unified W3C `PointerEvent`, touch/pen gestures, `VisualViewport`
//! * `mount_keyboard` — keyboard shortcuts, IME focus coordination, preview keys

use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use wasm_bindgen::prelude::*;

use crate::wgpu_backend::init_wgpu_backend;

mod inner;
mod mount;
mod mount_keyboard;
mod mount_pointer;

/// Mount the full OpenPencil web editor on `canvas_id`, rendered purely via
/// `wgpu` (WebGPU primary + WebGL2 fallback, zero CanvasKit / zero Skia).
#[wasm_bindgen]
pub async fn mount_web(canvas_id: String) -> Result<(), JsValue> {
    mount::mount_web(canvas_id).await
}

/// Backwards-compatible mount alias for host pages still invoking `mount_ck(id)`.
/// Routes directly to the pure-Rust `wgpu` web shell (`mount_web`).
#[wasm_bindgen]
pub async fn mount_ck(canvas_id: String) -> Result<(), JsValue> {
    mount::mount_web(canvas_id).await
}

/// Smoke entry for `wgpu` browser verification (paints a dark header bar + solid canvas).
#[wasm_bindgen]
pub async fn wgpu_smoke(canvas_id: String) -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    let mut be = init_wgpu_backend(&canvas_id, 1.0, 800, 300)
        .await
        .map_err(|err| JsValue::from_str(&err.to_string()))?;
    be.begin_frame();
    be.fill_rect(
        Rect {
            origin: Point2D::new(0.0, 0.0),
            size: Point2D::new(800.0, 300.0),
        },
        Color::WHITE,
    );
    be.fill_rect(
        Rect {
            origin: Point2D::new(0.0, 0.0),
            size: Point2D::new(800.0, 60.0),
        },
        Color {
            r: 0.06,
            g: 0.06,
            b: 0.06,
            a: 1.0,
        },
    );
    be.end_frame();
    if let Some(err) = be.last_error() {
        return Err(JsValue::from_str(&err.to_string()));
    }
    Ok(())
}

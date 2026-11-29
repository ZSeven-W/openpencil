//! Preview session construction over the pure-Rust `JianTextMeasure` backend.
//!
//! Both the `WgpuWebBackend` design canvas and Preview hit-test layout share
//! `jian-text` (`skrifa` + `parley`), keeping preview geometry aligned with
//! painted glyphs without any CanvasKit or JS text-measurement bridge.

use std::rc::Rc;

use op_pen_loader::JianTextMeasure;
use op_preview_core::PreviewSession;

/// Build a preview session backed by pure-Rust [`JianTextMeasure`].
pub fn enter_preview(
    doc: &jian_ops_schema::PenDocument,
    canvas_size: (f32, f32),
    active_theme: &std::collections::BTreeMap<String, String>,
    active_page_index: usize,
    presenting: bool,
    now_ms: u64,
) -> Result<PreviewSession, op_preview_core::PreviewEnterError> {
    let measure_backend = Rc::new(JianTextMeasure::new());

    PreviewSession::enter_with_host_motion_preference(
        doc,
        canvas_size,
        active_theme,
        active_page_index,
        false,
        presenting,
        measure_backend,
        op_preview_core::EDITOR_PREVIEW_CAPABILITIES,
        host_motion_preference(),
        now_ms,
    )
}

fn host_motion_preference() -> jian_ops_schema::motion::MotionPreference {
    #[cfg(target_arch = "wasm32")]
    {
        let reduced = web_sys::window()
            .and_then(|window| window.match_media("(prefers-reduced-motion: reduce)").ok())
            .flatten()
            .is_some_and(|query| query.matches());
        if reduced {
            return jian_ops_schema::motion::MotionPreference::Reduced;
        }
    }
    jian_ops_schema::motion::MotionPreference::Full
}

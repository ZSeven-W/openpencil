//! Remote image fetching + imported font registration.
//!
//! Remote images: the shared painter records `http(s)` misses into a
//! bounded queue; the engine drains it after every frame and hands each
//! `(request_id, url)` to the shell via the `remote_image_request`
//! upcall. The shell fetches on its own network path and pushes the bytes
//! back through [`op_remote_image_result`] — the next paint finds them in
//! the cache and draws the bitmap instead of the placeholder. Empty bytes
//! mark the fetch failed (the placeholder stays; the in-flight mark is
//! cleared so a later cache eviction may retry).
//!
//! Imported fonts: [`op_register_font`] feeds raw TTF/OTF bytes into
//! `jian-text`'s imported-font registry and rebuilds the layout scene, so
//! documents referencing the family re-measure and re-render with the
//! real glyphs (the same path the desktop's `FontStore` uses).

use crate::error::{FfiError, FfiResult};
use crate::lifecycle::{call_session, Session};
use crate::OpStatus;

/// Hard cap on remote image payloads (64 MiB) and font files (64 MiB).
const MEDIA_BYTE_CAP: usize = 64 * 1024 * 1024;

/// Drain pending remote-image misses recorded by the last paint and fire
/// the `remote_image_request` upcall for each. Called after every frame.
pub(crate) fn drain_remote_image_requests(session: &Session) {
    let requests =
        op_editor_ui::widgets::canvas_viewport_image::take_remote_image_requests(usize::MAX);
    if requests.is_empty() {
        return;
    }
    let Some(callback) = session.callbacks.remote_image_request else {
        return;
    };
    for (request_id, url) in requests {
        // SAFETY: `url` is live for the call; the shell must copy it
        // before returning (callbacks never re-enter the engine).
        unsafe {
            callback(
                session.callbacks.user_data,
                request_id,
                url.as_ptr(),
                url.len(),
            )
        };
    }
}

/// Push fetched remote-image bytes back into the engine (empty bytes =
/// fetch failed).
///
/// # Safety
///
/// `engine` must be live and `bytes` must cover `bytes_len` readable
/// bytes.
#[no_mangle]
pub unsafe extern "C" fn op_remote_image_result(
    engine: *mut crate::OpEngine,
    request_id: u64,
    bytes_ptr: *const u8,
    bytes_len: usize,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            let bytes = read_media_bytes(bytes_ptr, bytes_len, "remote image bytes")?;
            op_editor_ui::widgets::canvas_viewport_image::store_remote_image_bytes(
                request_id, bytes,
            );
            session.request_redraw();
            Ok(())
        })
    }
}

/// Register an imported TTF/OTF font (from the app bundle/assets) with
/// the engine's font registry and re-layout the document, so text set in
/// that family measures and renders with the real face.
///
/// # Safety
///
/// `engine` must be live and `bytes` must cover `bytes_len` readable
/// bytes.
#[no_mangle]
pub unsafe extern "C" fn op_register_font(
    engine: *mut crate::OpEngine,
    bytes_ptr: *const u8,
    bytes_len: usize,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            let bytes = read_media_bytes(bytes_ptr, bytes_len, "font bytes")?;
            crate::render_backend::register_imported_font(bytes)?;
            // The renderer registry and the editor's font-availability
            // snapshot are separate. Mobile bundle imports must update both,
            // just like desktop imports, or reopening a saved document reports
            // fonts missing even though its glyphs can already be rendered.
            #[cfg(feature = "editor")]
            if let Some(host) = session.editor.as_mut() {
                host.refresh_imported_fonts();
                host.refresh_missing_fonts_prompt();
            }
            // Font metrics changed: the layout scene must re-measure.
            session.rebuild_scene();
            session.request_redraw();
            Ok(())
        })
    }
}

/// Register a shipped scene-template `.op` document loaded on demand by the
/// mobile shell (e.g. from HarmonyOS HAP `rawfile/scene_templates/<id>.op`).
///
/// # Safety
///
/// `engine` must be live; `id_ptr` and `bytes_ptr` must cover their declared
/// readable lengths.
#[no_mangle]
pub unsafe extern "C" fn op_register_scene_template(
    engine: *mut crate::OpEngine,
    id_ptr: *const u8,
    id_len: usize,
    bytes_ptr: *const u8,
    bytes_len: usize,
) -> OpStatus {
    unsafe {
        call_session(engine, |_session| {
            let template_id =
                crate::error::read_utf8(id_ptr, id_len, crate::error::STRING_CAP, "template id")?;
            let bytes = read_media_bytes(bytes_ptr, bytes_len, "scene template bytes")?;
            if op_editor_core::scene_template_catalog::scene_template_document_route(&template_id)
                .is_none()
            {
                return Err(FfiError::invalid(format!(
                    "unknown scene template id `{template_id}`"
                )));
            }
            if bytes.is_empty() || std::str::from_utf8(&bytes).is_err() {
                return Err(FfiError::invalid(
                    "scene template payload must be non-empty valid UTF-8",
                ));
            }
            let _ = op_editor_core::scene_template_catalog::install_scene_template_document(
                &template_id,
                bytes,
            );
            Ok(())
        })
    }
}

/// Register a shipped scene-template or prompt-center preview JPEG loaded on
/// demand by the mobile shell (e.g. from HarmonyOS HAP
/// `rawfile/scene_template_previews/<id>.jpg` or
/// `rawfile/prompt_center_previews/<id>.jpg`).
///
/// Accepts either a canonical `web_assets` route
/// (`"/pkg/assets/scene_template_previews/<id>.jpg"`) or a relative rawfile
/// path (`"scene_template_previews/<id>.jpg"`).
///
/// # Safety
///
/// `engine` must be live; `route_ptr` and `bytes_ptr` must cover their
/// declared readable lengths.
#[no_mangle]
pub unsafe extern "C" fn op_register_preview_asset(
    engine: *mut crate::OpEngine,
    route_ptr: *const u8,
    route_len: usize,
    bytes_ptr: *const u8,
    bytes_len: usize,
) -> OpStatus {
    unsafe {
        call_session(engine, |session| {
            let raw_route = crate::error::read_utf8(
                route_ptr,
                route_len,
                crate::error::STRING_CAP,
                "preview asset route",
            )?;
            let route = if raw_route.starts_with(op_editor_core::web_assets::WEB_ASSET_ROUTE_PREFIX)
            {
                raw_route
            } else {
                format!(
                    "{}{}",
                    op_editor_core::web_assets::WEB_ASSET_ROUTE_PREFIX,
                    raw_route.trim_start_matches('/')
                )
            };
            let bytes = read_media_bytes(bytes_ptr, bytes_len, "preview asset bytes")?;
            if bytes.is_empty() {
                return Err(FfiError::invalid("preview asset payload must not be empty"));
            }
            if op_editor_core::web_assets::installed_bytes(&route).is_none()
                && !op_editor_ui::preview_assets::install_preview_asset(&route, bytes)
            {
                return Err(FfiError::invalid(format!(
                    "invalid or oversized preview asset route `{route}`"
                )));
            }
            session.request_redraw();
            Ok(())
        })
    }
}

/// Copy caller-owned media bytes with the payload cap applied.
///
/// # Safety
///
/// `pointer` must cover `length` readable bytes when non-null.
unsafe fn read_media_bytes(pointer: *const u8, length: usize, label: &str) -> FfiResult<Vec<u8>> {
    if length > MEDIA_BYTE_CAP {
        return Err(FfiError::invalid(format!(
            "{label} length exceeds {MEDIA_BYTE_CAP} bytes"
        )));
    }
    if length == 0 {
        return Ok(Vec::new());
    }
    if pointer.is_null() {
        return Err(FfiError::invalid(format!(
            "{label} pointer is null with nonzero length"
        )));
    }
    Ok(unsafe { std::slice::from_raw_parts(pointer, length) }.to_vec())
}

#[cfg(all(test, feature = "editor", feature = "wgpu-backend"))]
#[path = "media_font_tests.rs"]
mod font_tests;

#[cfg(test)]
mod scene_template_ffi_tests {
    use super::*;
    use crate::desc::OpCreateDesc;
    use std::ptr;

    #[test]
    fn register_scene_template_validates_id_and_utf8_payload() {
        let doc = r#"{"version":"1.0.0","children":[{"type":"rectangle","id":"r","width":40,"height":40}]}"#;
        let desc = OpCreateDesc {
            size: std::mem::size_of::<OpCreateDesc>(),
            doc_ptr: doc.as_ptr(),
            doc_len: doc.len(),
            width: 390.0,
            height: 844.0,
            dpr: 2.0,
            callbacks: ptr::null(),
            asset_base_ptr: ptr::null(),
            asset_base_len: 0,
            mode: 0,
            storage_root_ptr: ptr::null(),
            storage_root_len: 0,
            documents_root_ptr: ptr::null(),
            documents_root_len: 0,
        };
        let mut engine: *mut crate::OpEngine = ptr::null_mut();
        unsafe {
            assert_eq!(crate::op_create(&desc, &mut engine), OpStatus::Ok);
            let bad_id = b"no-such-template";
            let ok_doc = br#"{"version":"1.0.0","children":[]}"#;
            assert_eq!(
                op_register_scene_template(
                    engine,
                    bad_id.as_ptr(),
                    bad_id.len(),
                    ok_doc.as_ptr(),
                    ok_doc.len()
                ),
                OpStatus::InvalidArg
            );
            let good_id = b"metric-single-card";
            let bad_utf8 = [0xff_u8, 0xfe_u8];
            assert_eq!(
                op_register_scene_template(
                    engine,
                    good_id.as_ptr(),
                    good_id.len(),
                    bad_utf8.as_ptr(),
                    bad_utf8.len()
                ),
                OpStatus::InvalidArg
            );
            assert_eq!(
                op_register_scene_template(
                    engine,
                    good_id.as_ptr(),
                    good_id.len(),
                    ok_doc.as_ptr(),
                    ok_doc.len()
                ),
                OpStatus::Ok
            );
            let bad_preview = b"../evil.jpg";
            let jpg = [0xFF_u8, 0xD8, 0xFF, 0xE0];
            assert_eq!(
                op_register_preview_asset(
                    engine,
                    bad_preview.as_ptr(),
                    bad_preview.len(),
                    jpg.as_ptr(),
                    jpg.len()
                ),
                OpStatus::InvalidArg
            );
            let good_preview = b"scene_template_previews/metric-single-card.jpg";
            assert_eq!(
                op_register_preview_asset(
                    engine,
                    good_preview.as_ptr(),
                    good_preview.len(),
                    jpg.as_ptr(),
                    jpg.len()
                ),
                OpStatus::Ok
            );
            assert_eq!(crate::op_destroy(engine), OpStatus::Ok);
        }
    }
}

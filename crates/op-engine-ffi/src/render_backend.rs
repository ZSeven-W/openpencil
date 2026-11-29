//! Pure-Rust mobile rendering and font-registration backend boundary for
//! `op-engine-ffi` (iOS, Android, and HarmonyOS NEXT).
//!
//! All surface lifecycle, GPU presentation, offscreen CPU readback, and
//! imported-font registration calls route through `crate::wgpu_engine`
//! (`jian-gpu` + `jian-render` + `jian-text` + `jian-platform` + `jian-a11y`)
//! with zero C++ Skia linkage.

use std::ffi::c_void;

use thiserror::Error;

use crate::error::{FfiError, FfiResult};
use crate::lifecycle::Session;
use crate::OpStatus;

/// Active mobile rendering backend.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum MobileBackendKind {
    /// Pure-Rust `wgpu` (`jian-gpu` + `jian-render` + `jian-text`) backend.
    Wgpu,
}

impl MobileBackendKind {
    /// Resolve `OPENPENCIL_RENDERER` (always returns [`Self::Wgpu`] after Wave 4
    /// Skia decommission).
    pub fn from_env_value(_value: Option<&str>) -> Self {
        Self::Wgpu
    }

    /// Resolve the active backend from the process environment.
    pub fn from_env() -> Self {
        let env_val = std::env::var("OPENPENCIL_RENDERER").ok();
        Self::from_env_value(env_val.as_deref())
    }

    /// Compiled rendering backend.
    pub const fn active_compiled() -> Self {
        Self::Wgpu
    }

    /// Stable lowercase identifier for diagnostics and telemetry.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Wgpu => "wgpu",
        }
    }
}

/// Structured errors emitted by the mobile rendering / font backend boundary.
#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum MobileBackendError {
    /// No GPU surface is attached (`op_attach_surface` has not succeeded).
    #[error("no GPU surface attached (call op_attach_surface)")]
    SurfaceNotAttached,
    /// `wgpu-backend` feature was explicitly disabled (`--no-default-features`).
    #[error("wgpu mobile backend `{0}` requires the `wgpu-backend` feature")]
    WgpuBackendNotEnabled(&'static str),
    /// Native GPU surface attach or frame presentation failed.
    #[error("{0}")]
    GpuSurface(String),
    /// Imported font payload could not be parsed or registered.
    #[error("{0}")]
    InvalidFont(String),
}

impl From<MobileBackendError> for FfiError {
    fn from(err: MobileBackendError) -> Self {
        let status = match &err {
            MobileBackendError::SurfaceNotAttached
            | MobileBackendError::WgpuBackendNotEnabled(_) => OpStatus::NotReady,
            MobileBackendError::GpuSurface(_) => OpStatus::GpuError,
            MobileBackendError::InvalidFont(_) => OpStatus::InvalidArg,
        };
        FfiError::new(status, err.to_string())
    }
}

/// Borrowed platform GPU surface state owned by [`Session`] for the
/// attach -> suspend window (`CAMetalLayer*` on iOS/macOS, `ANativeWindow*`
/// on Android, `OHNativeWindow*` on HarmonyOS NEXT).
pub(crate) enum MobileSurfaceSlot {
    None,
    #[cfg(feature = "wgpu-backend")]
    WgpuAttached,
}

impl MobileSurfaceSlot {
    /// Whether a platform GPU surface is currently attached.
    pub(crate) const fn is_attached(&self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Build a platform GPU surface from a borrowed native handle.
///
/// # Safety
///
/// `handle` must point to a live platform layer/window (`CAMetalLayer*`,
/// `ANativeWindow*`, or `OHNativeWindow*`) that remains valid until
/// `op_suspend` or `op_destroy` returns.
pub(crate) fn attach_native_surface(
    session: &mut Session,
    handle: *mut c_void,
) -> FfiResult<MobileSurfaceSlot> {
    #[cfg(feature = "wgpu-backend")]
    {
        let pw = (session.logical.0 * session.dpr).round().max(1.0) as u32;
        let ph = (session.logical.1 * session.dpr).round().max(1.0) as u32;
        // SAFETY: caller upholds the borrowed-handle lifetime contract.
        unsafe {
            session
                .wgpu_engine
                .attach_surface(handle, (pw, ph), session.dpr)?;
        }
        Ok(MobileSurfaceSlot::WgpuAttached)
    }
    #[cfg(not(feature = "wgpu-backend"))]
    {
        let _ = (session, handle);
        Err(MobileBackendError::WgpuBackendNotEnabled("attach_surface").into())
    }
}

/// Present one GPU frame on `slot`, returning the slot back to `Session` along
/// with `Ok(true)` (painted), `Ok(false)` (drawable unavailable; retry), or an
/// error.
pub(crate) fn draw_gpu_frame(
    session: &mut Session,
    slot: MobileSurfaceSlot,
) -> (Option<MobileSurfaceSlot>, FfiResult<bool>) {
    match slot {
        MobileSurfaceSlot::None => {
            let _ = session;
            (None, Err(MobileBackendError::SurfaceNotAttached.into()))
        }
        #[cfg(feature = "wgpu-backend")]
        MobileSurfaceSlot::WgpuAttached => {
            let result = crate::wgpu_engine::render_gpu_frame(session);
            (Some(MobileSurfaceSlot::WgpuAttached), result)
        }
    }
}

/// Render one tightly-packed RGBA8888 CPU frame at `width x height`.
pub(crate) fn render_cpu_rgba8(
    session: &mut Session,
    width: i32,
    height: i32,
) -> FfiResult<Vec<u8>> {
    #[cfg(feature = "wgpu-backend")]
    {
        crate::wgpu_engine::render_cpu_frame(session, width, height)
    }
    #[cfg(not(feature = "wgpu-backend"))]
    {
        let _ = (session, width, height);
        Err(MobileBackendError::WgpuBackendNotEnabled("frame_cpu").into())
    }
}

/// Register raw TTF/OTF/TTC font bytes into `jian-text`'s font registry.
pub(crate) fn register_imported_font(bytes: Vec<u8>) -> FfiResult<()> {
    #[cfg(feature = "wgpu-backend")]
    {
        jian_text::register_imported_font(bytes)
            .map(|_| ())
            .map_err(|e| MobileBackendError::InvalidFont(e.to_string()).into())
    }
    #[cfg(not(feature = "wgpu-backend"))]
    {
        if !has_valid_sfnt_header(&bytes) {
            return Err(MobileBackendError::InvalidFont(
                "font bytes do not start with a valid TrueType/OpenType/TTC signature".to_owned(),
            )
            .into());
        }
        Ok(())
    }
}

/// Validate standard TrueType (`00 01 00 00`, `true`), OpenType (`OTTO`), or
/// TrueType Collection (`ttcf`) signatures.
#[cfg(any(not(feature = "wgpu-backend"), test))]
fn has_valid_sfnt_header(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    matches!(
        &bytes[..4],
        [0x00, 0x01, 0x00, 0x00] | b"OTTO" | b"true" | b"ttcf"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_kind_resolves_to_wgpu() {
        assert_eq!(
            MobileBackendKind::from_env_value(Some("wgpu")),
            MobileBackendKind::Wgpu
        );
        assert_eq!(
            MobileBackendKind::from_env_value(Some("skia")),
            MobileBackendKind::Wgpu
        );
        assert_eq!(
            MobileBackendKind::from_env_value(None),
            MobileBackendKind::Wgpu
        );
        assert_eq!(
            MobileBackendKind::active_compiled(),
            MobileBackendKind::Wgpu
        );
        assert_eq!(MobileBackendKind::Wgpu.as_str(), "wgpu");
    }

    #[test]
    fn backend_errors_map_to_stable_op_status_codes() {
        let not_ready: FfiError = MobileBackendError::SurfaceNotAttached.into();
        assert_eq!(not_ready.status, OpStatus::NotReady);

        let seam: FfiError = MobileBackendError::WgpuBackendNotEnabled("attach_surface").into();
        assert_eq!(seam.status, OpStatus::NotReady);
        assert!(seam.message.contains("wgpu-backend"));

        let gpu: FfiError = MobileBackendError::GpuSurface("lost".to_owned()).into();
        assert_eq!(gpu.status, OpStatus::GpuError);

        let font: FfiError = MobileBackendError::InvalidFont("bad font".to_owned()).into();
        assert_eq!(font.status, OpStatus::InvalidArg);
    }

    #[test]
    fn sfnt_header_validation_accepts_ttf_otf_ttc_and_rejects_garbage() {
        assert!(has_valid_sfnt_header(&[
            0x00, 0x01, 0x00, 0x00, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
        assert!(has_valid_sfnt_header(b"OTTO00000000"));
        assert!(has_valid_sfnt_header(b"ttcf00000000"));
        assert!(!has_valid_sfnt_header(b"not a font!!"));
        assert!(!has_valid_sfnt_header(b"short"));
    }

    #[cfg(feature = "wgpu-backend")]
    #[test]
    fn wgpu_backend_renders_op_document_and_registers_font_without_skia() {
        use crate::{
            op_create, op_destroy, op_frame_cpu, op_register_font, op_text_begin,
            op_text_caret_rect, op_text_end, OpCreateDesc, OpEngine,
        };
        use std::ptr;

        const DOC: &str = r##"{
          "version": "1.0.0",
          "name": "wgpu-mobile-smoke",
          "children": [
            {
              "type": "frame",
              "id": "f1",
              "name": "card",
              "x": 0,
              "y": 0,
              "width": 200,
              "height": 200,
              "layout": "none",
              "fill": [{ "type": "solid", "color": "#1E88E5" }],
              "children": [
                {
                  "type": "text",
                  "id": "t1",
                  "name": "title",
                  "content": "Hello OHOS wgpu",
                  "fontSize": 22,
                  "fontWeight": 500,
                  "x": 16,
                  "y": 16,
                  "textGrowth": "auto",
                  "width": "fit_content"
                }
              ]
            }
          ]
        }"##;
        const DEMO_FONT: &[u8] = include_bytes!("../tests/fixtures/player-font.ttf");

        let desc = OpCreateDesc {
            size: std::mem::size_of::<OpCreateDesc>(),
            doc_ptr: DOC.as_ptr(),
            doc_len: DOC.len(),
            width: 200.0,
            height: 200.0,
            dpr: 1.0,
            callbacks: ptr::null(),
            asset_base_ptr: ptr::null(),
            asset_base_len: 0,
            mode: 0,
            storage_root_ptr: ptr::null(),
            storage_root_len: 0,
            documents_root_ptr: ptr::null(),
            documents_root_len: 0,
        };
        let mut engine: *mut OpEngine = ptr::null_mut();
        assert_eq!(unsafe { op_create(&desc, &mut engine) }, OpStatus::Ok);
        assert!(!engine.is_null());

        assert_eq!(
            unsafe { op_register_font(engine, DEMO_FONT.as_ptr(), DEMO_FONT.len()) },
            OpStatus::Ok
        );
        let garbage = b"not-a-font";
        assert_eq!(
            unsafe { op_register_font(engine, garbage.as_ptr(), garbage.len()) },
            OpStatus::InvalidArg
        );

        let stride = 200 * 4;
        let mut rgba = vec![0u8; 200 * stride];
        assert_eq!(
            unsafe { op_frame_cpu(engine, 1_000, rgba.as_mut_ptr(), rgba.len(), stride) },
            OpStatus::Ok
        );
        let center_idx = (100 * 200 + 100) * 4;
        let px = &rgba[center_idx..center_idx + 4];
        assert!(
            px[2] > 180 && px[0] < 80 && px[3] == 255,
            "expected blue wgpu-rendered frame pixel, got {px:?}"
        );

        assert_eq!(
            unsafe { op_text_begin(engine, b"t1".as_ptr(), 2) },
            OpStatus::Ok
        );
        let mut caret = [f32::NAN; 4];
        assert_eq!(
            unsafe { op_text_caret_rect(engine, caret.as_mut_ptr()) },
            OpStatus::Ok
        );
        assert!(caret.iter().all(|v| v.is_finite() && *v >= 0.0));
        assert_eq!(unsafe { op_text_end(engine) }, OpStatus::Ok);

        assert_eq!(unsafe { op_destroy(engine) }, OpStatus::Ok);
    }
}

//! Desktop renderer selection and `wgpu` surface abstraction (Wave 4).
//!
//! `wgpu` (`jian-gpu` + `jian-render` + `jian-text` + `jian-a11y`) is the sole
//! desktop renderer. Legacy `OPENPENCIL_RENDERER=skia` values degrade cleanly
//! to `Wgpu` with an explicit [`RendererFallbackReason`].

use std::fmt;

use thiserror::Error;

/// Environment variable selecting the desktop renderer (`"wgpu"`, default).
pub const RENDERER_ENV_VAR: &str = "OPENPENCIL_RENDERER";

/// Supported desktop renderer backends (`Wgpu` is the sole active backend).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RendererKind {
    #[default]
    Wgpu,
}

impl RendererKind {
    /// Parse a renderer selector value (case-insensitive, whitespace-trimmed).
    /// Empty strings select the default (`Wgpu`).
    pub fn parse(raw: &str) -> Result<Self, RendererSelectionError> {
        let normalized = raw.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "" | "wgpu" | "gpu" => Ok(Self::Wgpu),
            "skia" | "gl" => Err(RendererSelectionError::DeprecatedSkiaRenderer),
            _ => Err(RendererSelectionError::UnknownRenderer {
                value: raw.trim().to_string(),
            }),
        }
    }

    /// Canonical lowercase identifier for logging and diagnostics.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Wgpu => "wgpu",
        }
    }
}

impl fmt::Display for RendererKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Structured error returned when parsing an explicit renderer selector fails.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RendererSelectionError {
    #[error("legacy Skia/GL renderer was removed in Wave 4; using wgpu")]
    DeprecatedSkiaRenderer,
    #[error("unknown renderer '{value}' (expected 'wgpu')")]
    UnknownRenderer { value: String },
}

/// Why the effective renderer differs from what the environment asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RendererFallbackReason {
    /// `OPENPENCIL_RENDERER=skia|gl` was requested after Skia decommission.
    DeprecatedSkiaRemoved,
    /// `OPENPENCIL_RENDERER` contained an unrecognized value.
    InvalidEnvValue(String),
}

impl fmt::Display for RendererFallbackReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeprecatedSkiaRemoved => f.write_str(
                "OPENPENCIL_RENDERER requested legacy Skia/GL, which was removed in Wave 4; \
                 running on pure-Rust wgpu",
            ),
            Self::InvalidEnvValue(value) => write!(
                f,
                "unrecognized OPENPENCIL_RENDERER='{value}'; running on pure-Rust wgpu"
            ),
        }
    }
}

/// Result of resolving [`RENDERER_ENV_VAR`] into a requested + active kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendererSelection {
    pub requested: RendererKind,
    pub active: RendererKind,
    pub fallback_reason: Option<RendererFallbackReason>,
}

impl Default for RendererSelection {
    fn default() -> Self {
        Self {
            requested: RendererKind::Wgpu,
            active: RendererKind::Wgpu,
            fallback_reason: None,
        }
    }
}

impl RendererSelection {
    /// Resolve from an optional environment variable value. Pure and deterministic.
    pub fn resolve_from_str(raw: Option<&str>) -> Self {
        let Some(raw) = raw else {
            return Self::default();
        };
        match RendererKind::parse(raw) {
            Ok(RendererKind::Wgpu) => Self::default(),
            Err(RendererSelectionError::DeprecatedSkiaRenderer) => Self {
                requested: RendererKind::Wgpu,
                active: RendererKind::Wgpu,
                fallback_reason: Some(RendererFallbackReason::DeprecatedSkiaRemoved),
            },
            Err(RendererSelectionError::UnknownRenderer { value }) => Self {
                requested: RendererKind::Wgpu,
                active: RendererKind::Wgpu,
                fallback_reason: Some(RendererFallbackReason::InvalidEnvValue(value)),
            },
        }
    }

    /// Read [`RENDERER_ENV_VAR`] from the process environment.
    pub fn from_env() -> Self {
        let env_val = std::env::var(RENDERER_ENV_VAR).ok();
        Self::resolve_from_str(env_val.as_deref())
    }
}

/// Structured errors across desktop `wgpu` surface operations.
#[derive(Debug, Error)]
pub enum DesktopSurfaceError {
    #[error("wgpu GPU error: {0}")]
    WgpuGpu(#[from] jian_gpu::GpuError),

    #[error("wgpu render error: {0}")]
    WgpuRender(#[from] jian_render::RenderError),

    #[error("desktop render surface is not ready ({width}x{height})")]
    SurfaceNotReady { width: u32, height: u32 },
}

impl DesktopSurfaceError {
    /// Whether this failure is a transient zero/1 px window-creation race that
    /// the desktop event loop should retry on the next tick.
    pub fn is_surface_not_ready(&self) -> bool {
        matches!(self, Self::SurfaceNotReady { .. })
    }

    /// Whether the swapchain reported that the window is currently minimized or
    /// completely occluded by other windows (expected on macOS / desktop hosts).
    pub fn is_surface_occluded(&self) -> bool {
        matches!(
            self,
            Self::WgpuGpu(jian_gpu::GpuError::SurfaceOther(msg))
                if msg.eq_ignore_ascii_case("surface occluded")
        )
    }
}

/// Backend-agnostic desktop surface lifecycle + `RenderBackend` dispatch trait.
#[cfg(all(
    feature = "desktop-host",
    any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
pub trait DesktopSurface {
    fn kind(&self) -> RendererKind;
    fn dpi(&self) -> f32;
    fn set_dpi(&mut self, dpi: f32);
    fn resize(&mut self, width: u32, height: u32) -> Result<(), DesktopSurfaceError>;
    fn paint_frame(
        &mut self,
        viewport_width: f32,
        viewport_height: f32,
        paint_fn: &mut dyn FnMut(&mut dyn op_editor_ui::RenderBackend),
    );
    fn teardown(&mut self) -> Result<(), DesktopSurfaceError>;
    fn decoded_images_mut(&mut self) -> &mut crate::DecodedImageStore;
}

/// Concrete desktop renderer owning the active `wgpu` surface + image store.
#[cfg(all(
    feature = "desktop-host",
    any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
pub struct DesktopRenderer {
    surface: Box<crate::wgpu_renderer::WgpuDesktopSurface>,
    decoded_images: crate::DecodedImageStore,
}

#[cfg(all(
    feature = "desktop-host",
    any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
impl DesktopRenderer {
    /// Construct the `wgpu` desktop renderer for `window`.
    pub fn new_for_window(
        window: &winit::window::Window,
        selection: &RendererSelection,
    ) -> Result<Self, DesktopSurfaceError> {
        if let Some(reason) = selection.fallback_reason.as_ref() {
            tracing::warn!(target: "op_host_native::renderer", "{reason}");
        }
        let surface = crate::wgpu_renderer::WgpuDesktopSurface::from_window(window)?;
        Ok(Self {
            surface: Box::new(surface),
            decoded_images: crate::DecodedImageStore::new(),
        })
    }

    /// Clear, scale by DPI, dispatch `WidgetHostNative::paint`, and present.
    /// Returns `true` when a frame was actually presented to the swapchain, or
    /// `false` if presentation was skipped (e.g. occluded surface) or failed.
    pub fn paint_with_host(
        &mut self,
        host: &mut crate::WidgetHostNative,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let mut paint_cb = |backend: &mut dyn op_editor_ui::RenderBackend| {
            host.paint(backend, viewport_width, viewport_height);
        };
        match self
            .surface
            .paint_frame_result(viewport_width, viewport_height, &mut paint_cb)
        {
            Ok(()) => true,
            Err(err) => {
                if err.is_surface_occluded() {
                    tracing::debug!(
                        target: "op_host_native::wgpu",
                        "wgpu desktop frame skipped: {err}"
                    );
                } else {
                    tracing::warn!(
                        target: "op_host_native::wgpu",
                        "wgpu desktop frame failed: {err}"
                    );
                }
                false
            }
        }
    }

    pub fn surface(&self) -> &crate::wgpu_renderer::WgpuDesktopSurface {
        &self.surface
    }

    pub fn surface_mut(&mut self) -> &mut crate::wgpu_renderer::WgpuDesktopSurface {
        &mut self.surface
    }
}

#[cfg(all(
    feature = "desktop-host",
    any(target_os = "macos", target_os = "linux", target_os = "windows")
))]
impl DesktopSurface for DesktopRenderer {
    fn kind(&self) -> RendererKind {
        RendererKind::Wgpu
    }

    fn dpi(&self) -> f32 {
        self.surface.dpi()
    }

    fn set_dpi(&mut self, next_dpi: f32) {
        self.surface.set_dpi(next_dpi);
    }

    fn resize(&mut self, width: u32, height: u32) -> Result<(), DesktopSurfaceError> {
        self.surface.resize(width, height)
    }

    fn paint_frame(
        &mut self,
        viewport_width: f32,
        viewport_height: f32,
        paint_fn: &mut dyn FnMut(&mut dyn op_editor_ui::RenderBackend),
    ) {
        if let Err(err) = self
            .surface
            .paint_frame_result(viewport_width, viewport_height, paint_fn)
        {
            if err.is_surface_occluded() {
                tracing::debug!(
                    target: "op_host_native::wgpu",
                    "wgpu desktop frame skipped: {err}"
                );
            } else {
                tracing::warn!(
                    target: "op_host_native::wgpu",
                    "wgpu desktop frame failed: {err}"
                );
            }
        }
    }

    fn teardown(&mut self) -> Result<(), DesktopSurfaceError> {
        self.surface.teardown()
    }

    fn decoded_images_mut(&mut self) -> &mut crate::DecodedImageStore {
        &mut self.decoded_images
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_kind_defaults_to_wgpu_and_reports_deprecated_skia() {
        assert_eq!(RendererKind::parse(""), Ok(RendererKind::Wgpu));
        assert_eq!(RendererKind::parse("wgpu"), Ok(RendererKind::Wgpu));
        assert_eq!(RendererKind::parse(" WGPU "), Ok(RendererKind::Wgpu));
        assert_eq!(RendererKind::parse("gpu"), Ok(RendererKind::Wgpu));
        assert_eq!(
            RendererKind::parse("skia"),
            Err(RendererSelectionError::DeprecatedSkiaRenderer)
        );
        assert_eq!(
            RendererKind::parse("gl"),
            Err(RendererSelectionError::DeprecatedSkiaRenderer)
        );
        assert_eq!(
            RendererKind::parse("metal"),
            Err(RendererSelectionError::UnknownRenderer {
                value: "metal".to_string()
            })
        );
    }

    #[test]
    fn renderer_selection_always_resolves_to_wgpu_with_reason_on_legacy_or_invalid() {
        assert_eq!(
            RendererSelection::resolve_from_str(None),
            RendererSelection::default()
        );
        assert_eq!(
            RendererSelection::resolve_from_str(Some("wgpu")),
            RendererSelection::default()
        );
        assert_eq!(
            RendererSelection::resolve_from_str(Some("skia")),
            RendererSelection {
                requested: RendererKind::Wgpu,
                active: RendererKind::Wgpu,
                fallback_reason: Some(RendererFallbackReason::DeprecatedSkiaRemoved),
            }
        );
        assert_eq!(
            RendererSelection::resolve_from_str(Some("bogus")),
            RendererSelection {
                requested: RendererKind::Wgpu,
                active: RendererKind::Wgpu,
                fallback_reason: Some(RendererFallbackReason::InvalidEnvValue("bogus".into())),
            }
        );
    }

    #[test]
    fn desktop_surface_error_classifies_surface_not_ready() {
        assert!(DesktopSurfaceError::SurfaceNotReady {
            width: 0,
            height: 0
        }
        .is_surface_not_ready());
        assert!(
            !DesktopSurfaceError::WgpuGpu(jian_gpu::GpuError::SurfaceLost).is_surface_not_ready()
        );
    }
}

//! OpenPencil native host — pure-Rust `wgpu` + `jian-render` + `jian-text` +
//! `jian-a11y` desktop and mobile widget host (Wave 4; zero Skia / zero GL).

#[cfg(target_arch = "wasm32")]
compile_error!(
    "op-host-native must NOT be compiled for wasm32 targets. \
     Use op-host-web for browser builds."
);

pub mod raster_decode;
pub mod renderer_seam;
pub mod wgpu_renderer;

#[cfg(feature = "desktop-host")]
#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
))]
pub mod boolean_ops;

#[cfg(feature = "widget-host")]
#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
))]
pub mod widget_host;

#[cfg(feature = "widget-host")]
#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
))]
pub use op_preview_core as preview;

pub use raster_decode::{
    decode_raster, decode_raster_capped, encode_rgba8_to_png, enumerate_system_font_families,
    resolvable_system_font_families, DecodedImageStore, DecodedRaster,
};

#[cfg(feature = "widget-host")]
#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
))]
pub use preview::{PreviewEnterError, PreviewLayoutError, PreviewSession};

#[cfg(feature = "widget-host")]
#[cfg(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "windows",
    target_os = "ios",
    target_os = "android"
))]
pub use widget_host::{CursorHint, WidgetHostNative};

#[cfg(feature = "widget-host")]
pub use op_auth_bridge::MobileSsoRegion;

pub use jian_gpu::GpuError;
pub use renderer_seam::{
    DesktopSurfaceError, RendererFallbackReason, RendererKind, RendererSelection,
    RendererSelectionError, RENDERER_ENV_VAR,
};
pub use wgpu_renderer::{sample_rgba8_pixel, WgpuDesktopRenderer, WgpuDesktopSurface};

#[cfg(feature = "desktop-host")]
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub use renderer_seam::{DesktopRenderer, DesktopSurface};

#[cfg(test)]
pub(crate) mod wgpu_headless_test_support {
    use std::sync::{LazyLock, Mutex, MutexGuard};

    static WGPU_HEADLESS_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

    /// Serialize headless `wgpu` device creation, pipeline compilation, and
    /// teardown across unit-test threads so software Vulkan drivers
    /// (Mesa Lavapipe / LLVMpipe) never race across concurrent `VkDevice`s.
    pub(crate) fn acquire() -> MutexGuard<'static, ()> {
        WGPU_HEADLESS_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
pub(crate) mod font_registry_test_support {
    use std::sync::{LazyLock, Mutex, MutexGuard};

    static LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

    pub(crate) fn lock() -> MutexGuard<'static, ()> {
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(all(
    test,
    feature = "widget-host",
    any(
        target_os = "macos",
        target_os = "linux",
        target_os = "windows",
        target_os = "ios",
        target_os = "android"
    )
))]
pub(crate) mod agent_indicator_test_support {
    use std::sync::{LazyLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

    static LOCK: LazyLock<RwLock<()>> = LazyLock::new(|| RwLock::new(()));

    pub(crate) fn read() -> RwLockReadGuard<'static, ()> {
        LOCK.read().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn write() -> RwLockWriteGuard<'static, ()> {
        LOCK.write().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(feature = "bundled-design-fonts")]
pub mod bundled_design_fonts;

//! Pure-Rust `wgpu` desktop renderer and swapchain surface (`wgpu-backend`).
//!
//! Backed by `jian-gpu` (`GpuContext`, `SurfaceSlot`, `OffscreenTarget`),
//! `jian-render` (`GpuRenderer`, `PainterSceneAdapter`, `JianTextEngine`),
//! `jian-text` (global font registry), and `jian-a11y` (`DesktopBridge`).
//!
//! All rendering strictly preserves the non-linear sRGB `*Unorm` +
//! Premultiplied Alpha invariant enforced by `jian-gpu` and `jian-render`.

use std::sync::Arc;

use jian_a11y::DesktopBridge;
use jian_gpu::{GpuConfig, GpuContext, GpuError, OffscreenTarget, PhysicalSize, SurfaceSlot};
use jian_render::{Color4, GpuRenderer, JianTextEngine, PainterSceneAdapter, RenderScene};
use op_editor_ui::RenderBackend;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

use crate::renderer_seam::DesktopSurfaceError;

/// Convert a logical size and DPI factor into clamped physical pixel dimensions.
fn scaled_physical_dimensions(logical_w: u32, logical_h: u32, dpi: f32) -> (u32, u32) {
    let scale = if dpi.is_finite() && dpi > 0.0 {
        f64::from(dpi)
    } else {
        1.0
    };
    let pw = ((f64::from(logical_w.max(1)) * scale).round() as u32).max(1);
    let ph = ((f64::from(logical_h.max(1)) * scale).round() as u32).max(1);
    (pw, ph)
}

/// Apply logical-to-physical DPI scaling to a recorded [`RenderScene`].
fn apply_dpi_scale(scene: RenderScene, dpi: f32) -> RenderScene {
    scene.into_dpi_scaled(dpi)
}

/// Refresh `text_engine` whenever the global `jian-text` font registry changes.
fn sync_text_engine_fonts(text_engine: &mut Arc<JianTextEngine>, last_gen: &mut u64) {
    let current = jian_text::font_generation();
    if current != *last_gen {
        *text_engine = Arc::new(JianTextEngine::new());
        *last_gen = current;
    }
}

/// Desktop swapchain surface backed by `jian_gpu::GpuContext` + `SurfaceSlot`
/// and `jian_render::GpuRenderer`.
pub struct WgpuDesktopSurface {
    ctx: GpuContext,
    slot: SurfaceSlot,
    renderer: GpuRenderer,
    text_engine: Arc<JianTextEngine>,
    a11y_bridge: DesktopBridge,
    raw_window_handle: Option<RawWindowHandle>,
    raw_display_handle: Option<RawDisplayHandle>,
    physical_width: u32,
    physical_height: u32,
    dpi: f32,
    font_generation: u64,
    frame_count: u64,
    recovery_count: u64,
}

impl WgpuDesktopSurface {
    /// Attach a `wgpu` desktop swapchain to raw window + display handles.
    ///
    /// # Safety
    /// The caller must guarantee that `raw_window_handle` remains valid until
    /// [`Self::teardown`] or [`Drop`], and that the display connection behind
    /// `raw_display_handle` remains valid until [`Drop`] (the GPU instance is
    /// bound to it).
    pub unsafe fn from_raw_handles(
        raw_window_handle: RawWindowHandle,
        raw_display_handle: RawDisplayHandle,
        width: u32,
        height: u32,
        dpi: f32,
    ) -> Result<Self, DesktopSurfaceError> {
        if width <= 1 || height <= 1 {
            return Err(DesktopSurfaceError::SurfaceNotReady { width, height });
        }

        let safe_dpi = if dpi.is_finite() && dpi > 0.0 {
            dpi
        } else {
            1.0
        };
        // Pick the adapter against the real window: on Linux this keeps
        // rendering on the GPU that owns the screen instead of the most
        // powerful one (a dGPU frame handed across PRIME froze the dGPU's own
        // external output, #307), and binds GL to the window's display so it
        // remains a working fallback.
        // Safety: forwarded from this function's contract; the display
        // connection is owned by the event loop and outlives this surface.
        let (ctx, slot) = unsafe {
            GpuContext::new_with_raw_surface(
                GpuConfig {
                    label: "op-host-desktop-wgpu".to_string(),
                    ..GpuConfig::default()
                },
                raw_window_handle,
                raw_display_handle,
                PhysicalSize::new(width, height),
                safe_dpi,
            )
        }?;

        let renderer = GpuRenderer::new(&ctx);
        let font_generation = jian_text::font_generation();
        let text_engine = Arc::new(JianTextEngine::new());

        tracing::info!(
            target: "op_host_native::wgpu",
            adapter = %ctx.capabilities().name,
            backend = ?ctx.capabilities().backend,
            device_type = ?ctx.capabilities().device_type,
            msaa = ctx.capabilities().msaa_sample_count,
            width,
            height,
            dpi = safe_dpi,
            "initialized wgpu desktop surface"
        );

        Ok(Self {
            ctx,
            slot,
            renderer,
            text_engine,
            a11y_bridge: DesktopBridge::new(),
            raw_window_handle: Some(raw_window_handle),
            raw_display_handle: Some(raw_display_handle),
            physical_width: width,
            physical_height: height,
            dpi: safe_dpi,
            font_generation,
            frame_count: 0,
            recovery_count: 0,
        })
    }

    /// Construct a `wgpu` swapchain bound to a `winit` desktop window.
    #[cfg(all(
        feature = "desktop-host",
        any(target_os = "macos", target_os = "linux", target_os = "windows")
    ))]
    pub fn from_window(window: &winit::window::Window) -> Result<Self, DesktopSurfaceError> {
        use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

        let inner = window.inner_size();
        if inner.width <= 1 || inner.height <= 1 {
            return Err(DesktopSurfaceError::SurfaceNotReady {
                width: inner.width,
                height: inner.height,
            });
        }
        let raw_window = window
            .window_handle()
            .map_err(|err| GpuError::InvalidWindowHandle(err.to_string()))?
            .as_raw();
        let raw_display = window
            .display_handle()
            .map_err(|err| GpuError::InvalidWindowHandle(err.to_string()))?
            .as_raw();

        // Safety: `DesktopApp` calls `DesktopSurface::teardown` before dropping
        // the `winit::window::Window` so the surface is detached while handles
        // are still live. The display connection belongs to the event loop,
        // which outlives every window surface.
        unsafe {
            Self::from_raw_handles(
                raw_window,
                raw_display,
                inner.width,
                inner.height,
                window.scale_factor() as f32,
            )
        }
    }

    pub fn dpi(&self) -> f32 {
        self.dpi
    }

    pub fn set_dpi(&mut self, next_dpi: f32) {
        if !next_dpi.is_finite() || next_dpi <= 0.0 {
            return;
        }
        self.dpi = next_dpi;
        if self.slot.is_attached() {
            let size = PhysicalSize::new(self.physical_width, self.physical_height);
            if let Err(err) = self.slot.resize(&self.ctx, size, self.dpi) {
                tracing::warn!(
                    target: "op_host_native::wgpu",
                    "failed to reconfigure surface after DPI change: {err}"
                );
            }
        }
    }

    pub fn physical_size(&self) -> (u32, u32) {
        (self.physical_width, self.physical_height)
    }

    pub fn device_epoch(&self) -> u64 {
        self.ctx.device_epoch()
    }

    pub fn recovery_count(&self) -> u64 {
        self.recovery_count
    }

    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    pub fn adapter_name(&self) -> &str {
        &self.ctx.capabilities().name
    }

    pub fn a11y_bridge(&self) -> &DesktopBridge {
        &self.a11y_bridge
    }

    pub fn a11y_bridge_mut(&mut self) -> &mut DesktopBridge {
        &mut self.a11y_bridge
    }

    pub fn text_engine(&self) -> &Arc<JianTextEngine> {
        &self.text_engine
    }

    pub fn register_font_bytes(&self, bytes: Vec<u8>) {
        self.text_engine.register_font_bytes(bytes);
    }

    /// Resize the swapchain and its MSAA/depth-stencil auxiliary attachments.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), DesktopSurfaceError> {
        self.physical_width = width.max(1);
        self.physical_height = height.max(1);
        if self.slot.is_attached() {
            self.slot.resize(
                &self.ctx,
                PhysicalSize::new(self.physical_width, self.physical_height),
                self.dpi,
            )?;
        }
        Ok(())
    }

    /// Recover the `wgpu` device, rebuild GPU caches, and re-attach the
    /// swapchain if a `DeviceLost` event occurred.
    pub fn recover_if_device_lost(&mut self) -> Result<bool, DesktopSurfaceError> {
        if !self.ctx.is_device_lost() {
            return Ok(false);
        }
        let reason = self
            .ctx
            .last_error()
            .unwrap_or_else(|| "unknown device loss".to_string());
        tracing::warn!(
            target: "op_host_native::wgpu",
            epoch = self.ctx.device_epoch(),
            %reason,
            "wgpu device lost; recreating device and swapchain"
        );
        self.slot.detach_surface();
        let new_epoch = self.ctx.recover()?;
        self.renderer.sync_epoch(&self.ctx);
        if let (Some(win), Some(disp)) = (self.raw_window_handle, self.raw_display_handle) {
            // Safety: handles are cleared in `teardown` before the window drops.
            unsafe {
                self.slot.attach_surface(
                    &self.ctx,
                    win,
                    disp,
                    PhysicalSize::new(self.physical_width, self.physical_height),
                    self.dpi,
                )?;
            }
        }
        self.recovery_count += 1;
        tracing::info!(
            target: "op_host_native::wgpu",
            new_epoch,
            recoveries = self.recovery_count,
            "wgpu desktop device recovered"
        );
        Ok(true)
    }

    /// Record a `RenderBackend` (`jian_widgets::Painter`) frame via
    /// [`PainterSceneAdapter`], submit to the swapchain, and present.
    pub fn paint_frame_result(
        &mut self,
        viewport_width: f32,
        viewport_height: f32,
        paint_fn: &mut dyn FnMut(&mut dyn RenderBackend),
    ) -> Result<(), DesktopSurfaceError> {
        if !self.slot.is_attached() {
            return Err(DesktopSurfaceError::from(GpuError::SurfaceDetached));
        }
        self.recover_if_device_lost()?;
        sync_text_engine_fonts(&mut self.text_engine, &mut self.font_generation);

        // Acquire the swapchain drawable BEFORE running `paint_fn` so a
        // transient occluded/not-ready surface returns early without mutating
        // host first-paint state (`shown_at_ms`, dirty flags) or discarding a
        // rendered frame.
        let frame = self.acquire_frame_with_recovery()?;

        let logical_w = viewport_width.max(1.0).round() as u32;
        let logical_h = viewport_height.max(1.0).round() as u32;
        let mut adapter = PainterSceneAdapter::with_shared_text_engine(
            logical_w,
            logical_h,
            self.dpi,
            Arc::clone(&self.text_engine),
        )
        .with_baseline_text_origin(true);
        adapter.set_resident_cached_layers(self.renderer.cached_layer_keys());
        adapter.set_max_cached_layer_edge_px(self.renderer.max_cached_layer_edge_px(&self.ctx));
        adapter.set_clear_color(op_editor_ui::Color::BLACK);
        RenderBackend::begin_frame(&mut adapter);
        paint_fn(&mut adapter);
        RenderBackend::end_frame(&mut adapter);

        let scene = apply_dpi_scale(adapter.take_scene(), self.dpi);
        let render_view = self.slot.msaa_view().unwrap_or(&frame.color_view);
        let resolve_view = self.slot.msaa_view().map(|_| &frame.color_view);
        let depth_stencil_view = self
            .slot
            .depth_stencil_view()
            .ok_or(GpuError::SurfaceDetached)?;

        self.renderer.render_to_views(
            &self.ctx,
            &frame.output.texture,
            &frame.color_view,
            render_view,
            resolve_view,
            depth_stencil_view,
            (frame.physical_size.width, frame.physical_size.height),
            frame.view_format.to_wgpu(),
            self.slot.sample_count(),
            &scene,
        )?;
        frame.present();
        self.frame_count += 1;
        Ok(())
    }

    fn acquire_frame_with_recovery(
        &mut self,
    ) -> Result<jian_gpu::SurfaceFrame, DesktopSurfaceError> {
        match self.slot.acquire_frame(&self.ctx) {
            Ok(frame) => Ok(frame),
            Err(GpuError::SurfaceOutdated) => {
                self.slot.resize(
                    &self.ctx,
                    PhysicalSize::new(self.physical_width, self.physical_height),
                    self.dpi,
                )?;
                Ok(self.slot.acquire_frame(&self.ctx)?)
            }
            Err(GpuError::SurfaceLost) => {
                self.ctx.mark_device_lost("swapchain surface lost");
                self.recover_if_device_lost()?;
                Ok(self.slot.acquire_frame(&self.ctx)?)
            }
            Err(err) => Err(err.into()),
        }
    }

    /// Idempotently detach the swapchain and drop raw window handles.
    pub fn teardown(&mut self) -> Result<(), DesktopSurfaceError> {
        self.raw_window_handle = None;
        self.raw_display_handle = None;
        self.slot.detach_surface();
        Ok(())
    }
}

impl Drop for WgpuDesktopSurface {
    fn drop(&mut self) {
        let _ = self.teardown();
    }
}

/// Headless pure-Rust `wgpu` desktop renderer driving [`PainterSceneAdapter`]
/// onto a `4x MSAA` non-sRGB [`OffscreenTarget`] with full resize, DPI, and
/// `DeviceLost` epoch recovery support.
pub struct WgpuDesktopRenderer {
    ctx: GpuContext,
    renderer: GpuRenderer,
    target: OffscreenTarget,
    text_engine: Arc<JianTextEngine>,
    a11y_bridge: DesktopBridge,
    logical_width: u32,
    logical_height: u32,
    dpi: f32,
    font_generation: u64,
    recovery_count: u64,
}

impl WgpuDesktopRenderer {
    /// Initialize a headless `wgpu` renderer with `logical_width x logical_height`
    /// and scale factor `dpi`.
    pub fn new_headless(
        logical_width: u32,
        logical_height: u32,
        dpi: f32,
    ) -> Result<Self, DesktopSurfaceError> {
        let safe_dpi = if dpi.is_finite() && dpi > 0.0 {
            dpi
        } else {
            1.0
        };
        let lw = logical_width.max(1);
        let lh = logical_height.max(1);
        let (pw, ph) = scaled_physical_dimensions(lw, lh, safe_dpi);

        let ctx = GpuContext::new_headless(GpuConfig::headless())?;
        let renderer = GpuRenderer::new(&ctx);
        let target = OffscreenTarget::new(&ctx, pw, ph)?;
        let font_generation = jian_text::font_generation();

        Ok(Self {
            ctx,
            renderer,
            target,
            text_engine: Arc::new(JianTextEngine::new()),
            a11y_bridge: DesktopBridge::new(),
            logical_width: lw,
            logical_height: lh,
            dpi: safe_dpi,
            font_generation,
            recovery_count: 0,
        })
    }

    pub fn logical_size(&self) -> (u32, u32) {
        (self.logical_width, self.logical_height)
    }

    pub fn physical_size(&self) -> (u32, u32) {
        (self.target.width(), self.target.height())
    }

    pub fn dpi(&self) -> f32 {
        self.dpi
    }

    pub fn device_epoch(&self) -> u64 {
        self.ctx.device_epoch()
    }

    pub fn recovery_count(&self) -> u64 {
        self.recovery_count
    }

    pub fn adapter_name(&self) -> &str {
        &self.ctx.capabilities().name
    }

    pub fn a11y_bridge(&self) -> &DesktopBridge {
        &self.a11y_bridge
    }

    pub fn a11y_bridge_mut(&mut self) -> &mut DesktopBridge {
        &mut self.a11y_bridge
    }

    pub fn text_engine(&self) -> &Arc<JianTextEngine> {
        &self.text_engine
    }

    pub fn register_font_bytes(&self, bytes: Vec<u8>) {
        self.text_engine.register_font_bytes(bytes);
    }

    /// Resize the logical viewport and rebuild the offscreen target if physical
    /// dimensions changed.
    #[tracing::instrument(skip(self))]
    pub fn resize(
        &mut self,
        logical_width: u32,
        logical_height: u32,
    ) -> Result<(), DesktopSurfaceError> {
        tracing::info!(
            target: "op_host_native::wgpu",
            logical_width,
            logical_height,
            "resize"
        );
        self.logical_width = logical_width.max(1);
        self.logical_height = logical_height.max(1);
        self.rebuild_target_if_needed()
    }

    /// Update the scale factor (`dpi`) and rebuild the offscreen target to match.
    #[tracing::instrument(skip(self))]
    pub fn set_dpi(&mut self, next_dpi: f32) -> Result<(), DesktopSurfaceError> {
        if !next_dpi.is_finite() || next_dpi <= 0.0 {
            return Ok(());
        }
        tracing::info!(target: "op_host_native::wgpu", next_dpi, "set_dpi");
        self.dpi = next_dpi;
        self.rebuild_target_if_needed()
    }

    /// Simulate a driver `DeviceLost` event (used to exercise epoch recovery).
    pub fn simulate_device_lost(&self, reason: impl Into<String>) {
        self.ctx.mark_device_lost(reason);
    }

    /// Recreate the GPU device, flush stale caches, and rebuild the offscreen
    /// target if a `DeviceLost` occurred.
    #[tracing::instrument(skip(self))]
    pub fn recover_if_device_lost(&mut self) -> Result<bool, DesktopSurfaceError> {
        if !self.ctx.is_device_lost() {
            return Ok(false);
        }
        let _new_epoch = self.ctx.recover()?;
        self.renderer.sync_epoch(&self.ctx);
        let (pw, ph) =
            scaled_physical_dimensions(self.logical_width, self.logical_height, self.dpi);
        self.target = OffscreenTarget::new(&self.ctx, pw, ph)?;
        self.recovery_count += 1;
        Ok(true)
    }

    /// Idempotent teardown hook for headless renderers.
    #[tracing::instrument(skip(self))]
    pub fn teardown(&mut self) -> Result<(), DesktopSurfaceError> {
        tracing::info!(target: "op_host_native::wgpu", "teardown");
        let _ = self.ctx.device().poll(jian_gpu::wgpu::PollType::Poll);
        Ok(())
    }

    /// Paint a frame through [`PainterSceneAdapter`] with an explicit clear color
    /// and read back premultiplied sRGB `RGBA8` pixels.
    #[tracing::instrument(skip(self, paint_fn))]
    pub fn paint_to_rgba8_with_clear<F>(
        &mut self,
        clear_color: op_editor_ui::Color,
        paint_fn: F,
    ) -> Result<Vec<u8>, DesktopSurfaceError>
    where
        F: FnOnce(&mut dyn RenderBackend),
    {
        tracing::info!(target: "op_host_native::wgpu", "paint_to_rgba8");
        self.recover_if_device_lost()?;
        self.rebuild_target_if_needed()?;
        sync_text_engine_fonts(&mut self.text_engine, &mut self.font_generation);

        let mut adapter = PainterSceneAdapter::with_shared_text_engine(
            self.logical_width,
            self.logical_height,
            self.dpi,
            Arc::clone(&self.text_engine),
        )
        .with_baseline_text_origin(true);
        adapter.set_resident_cached_layers(self.renderer.cached_layer_keys());
        adapter.set_max_cached_layer_edge_px(self.renderer.max_cached_layer_edge_px(&self.ctx));
        adapter.set_clear_color(clear_color);
        RenderBackend::begin_frame(&mut adapter);
        paint_fn(&mut adapter);
        RenderBackend::end_frame(&mut adapter);

        let scene = apply_dpi_scale(adapter.take_scene(), self.dpi);
        self.renderer
            .render_to_offscreen(&self.ctx, &self.target, &scene)?;
        Ok(self.target.readback_rgba8(&self.ctx)?)
    }

    /// Paint a frame through [`PainterSceneAdapter`] and read back premultiplied
    /// sRGB `RGBA8` pixels.
    pub fn paint_to_rgba8<F>(&mut self, paint_fn: F) -> Result<Vec<u8>, DesktopSurfaceError>
    where
        F: FnOnce(&mut dyn RenderBackend),
    {
        self.paint_to_rgba8_with_clear(op_editor_ui::Color::BLACK, paint_fn)
    }

    /// Paint a live [`crate::WidgetHostNative`] editor frame into an RGBA8 buffer.
    #[cfg(all(
        feature = "widget-host",
        any(
            target_os = "macos",
            target_os = "linux",
            target_os = "windows",
            target_os = "ios",
            target_os = "android"
        )
    ))]
    pub fn paint_host_to_rgba8(
        &mut self,
        host: &mut crate::WidgetHostNative,
    ) -> Result<Vec<u8>, DesktopSurfaceError> {
        let vw = self.logical_width as f32;
        let vh = self.logical_height as f32;
        self.paint_to_rgba8(|backend| {
            host.paint(backend, vw, vh);
        })
    }

    fn rebuild_target_if_needed(&mut self) -> Result<(), DesktopSurfaceError> {
        let (pw, ph) =
            scaled_physical_dimensions(self.logical_width, self.logical_height, self.dpi);
        if self.target.width() != pw
            || self.target.height() != ph
            || self.target.device_epoch() != self.ctx.device_epoch()
        {
            self.target = OffscreenTarget::new(&self.ctx, pw, ph)?;
        }
        Ok(())
    }
}

/// Helper to sample a single `[r, g, b, a]` pixel from an RGBA8 readback buffer.
pub fn sample_rgba8_pixel(rgba8: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    OffscreenTarget::sample_pixel(rgba8, width, x, y)
}

/// Clear color helper returning opaque black in `jian_render::Color4`.
pub const fn default_clear_color() -> Color4 {
    Color4::BLACK
}

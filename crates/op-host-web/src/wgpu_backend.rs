//! Pure-Rust WebGPU / WebGL2 web rendering backend (`WgpuWebBackend`, Wave 3b).
//!
//! Implements [`op_editor_ui::RenderBackend`] (the shared painter trait) directly
//! on top of `jian-gpu` (`wgpu` WebGPU primary + WebGL2 fallback, non-linear
//! Premultiplied sRGB Gamma-space blending), `jian-render` (`PainterSceneAdapter`
//! and `GpuRenderer`), `jian-text` (`JianTextEngine` + `skrifa`/`parley`), and
//! `jian-a11y` (`LiveAnnounceQueue`).
//!
//! Runs in both standalone zero-CanvasKit builds (`--no-default-features --features web,wgpu-backend`)
//! and dual-run builds (`--features canvaskit,wgpu-backend`, selected via `?renderer=wgpu`).

use std::sync::Arc;

use jian_a11y::{LiveAnnounceQueue, LiveAnnouncement, LivePoliteness};
use jian_gpu::{AdapterCapabilities, GpuContext, OffscreenTarget, SurfaceSlot};
use jian_render::{GpuRenderer, JianTextEngine, PainterSceneAdapter};
use op_editor_ui::Color;
use thiserror::Error;

// The canvas rasterizer and the loss listeners only run in the browser; on
// native their pure helpers are reached by unit tests alone.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod browser_measure;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod browser_text;
mod mount;
mod painter;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod recovery;
mod surface;

pub use browser_measure::install_browser_aware_layout_measure;
pub use mount::{mount_wgpu, WgpuWebShell};

/// Structured error returned by [`WgpuWebBackend`] initialization and frame present.
#[derive(Debug, Error)]
pub enum WgpuWebError {
    #[error("browser window is unavailable")]
    WindowUnavailable,

    #[error("browser document is unavailable")]
    DocumentUnavailable,

    #[error("canvas element '{0}' was not found in the DOM")]
    CanvasNotFound(String),

    #[error("DOM element '{0}' is not a <canvas>")]
    NotCanvasElement(String),

    #[error("wgpu GPU context/surface error: {0}")]
    Gpu(#[from] jian_gpu::GpuError),

    #[error("wgpu scene render error: {0}")]
    Render(#[from] jian_render::RenderError),

    #[error("wgpu web backend operation unsupported on this target: {0}")]
    UnsupportedOnHost(&'static str),
}

/// Pure-Rust `wgpu` web renderer implementing [`op_editor_ui::RenderBackend`].
pub struct WgpuWebBackend {
    ctx: GpuContext,
    surface: SurfaceSlot,
    offscreen: Option<OffscreenTarget>,
    renderer: GpuRenderer,
    pub(super) painter: PainterSceneAdapter,
    text_engine: Arc<JianTextEngine>,
    /// Browser canvas text path for runs the registered fonts cannot cover.
    browser_text: browser_text::BrowserText,
    a11y_announcements: LiveAnnounceQueue,
    imported_families: Vec<String>,
    pub(super) clear_color: Color,
    pub(super) dpr: f32,
    logical_w: u32,
    logical_h: u32,
    frames_presented: u64,
    last_error: Option<WgpuWebError>,
    /// Canvas loss listeners + async context rebuild (browser only).
    #[cfg(target_arch = "wasm32")]
    recovery: recovery::WebRecovery,
    /// Host frame request, re-armed on every rebuilt context.
    repaint_hook: Option<fn()>,
}

impl WgpuWebBackend {
    /// Initialize `WgpuWebBackend` attached to a browser `<canvas>` element
    /// (WebGPU primary, automatic WebGL2 fallback via `jian_gpu::GpuContext`).
    #[cfg(target_arch = "wasm32")]
    pub async fn init_for_canvas(
        canvas: &web_sys::HtmlCanvasElement,
        dpr: f32,
        logical_w: u32,
        logical_h: u32,
    ) -> Result<Self, WgpuWebError> {
        let dpr = sanitize_dpr(dpr);
        let logical_w = logical_w.max(1);
        let logical_h = logical_h.max(1);
        let physical = surface::compute_physical_size(logical_w, logical_h, dpr);

        let (ctx, surface_slot) = surface::init_context_and_canvas(canvas, physical, dpr).await?;

        let renderer = GpuRenderer::new(&ctx);
        // No platform font fallback in the browser: registered faces back the
        // generic families so a missing authored family still shapes.
        let text_engine = Arc::new(JianTextEngine::bundled_with_registered_fallback());
        let painter = PainterSceneAdapter::with_shared_text_engine(
            logical_w,
            logical_h,
            dpr,
            Arc::clone(&text_engine),
        )
        .with_baseline_text_origin(true);

        Ok(Self {
            ctx,
            surface: surface_slot,
            offscreen: None,
            renderer,
            painter,
            text_engine,
            browser_text: browser_text::BrowserText::new(),
            a11y_announcements: LiveAnnounceQueue::default(),
            imported_families: Vec::new(),
            clear_color: Color::rgb_u8(24, 24, 27),
            dpr,
            logical_w,
            logical_h,
            frames_presented: 0,
            last_error: None,
            recovery: recovery::WebRecovery::install(canvas),
            repaint_hook: None,
        })
    }

    /// Initialize a headless offscreen `WgpuWebBackend` for native CI/unit tests.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless(dpr: f32, logical_w: u32, logical_h: u32) -> Result<Self, WgpuWebError> {
        let dpr = sanitize_dpr(dpr);
        let logical_w = logical_w.max(1);
        let logical_h = logical_h.max(1);
        let physical = surface::compute_physical_size(logical_w, logical_h, dpr);

        let ctx = GpuContext::new_headless(jian_gpu::GpuConfig::headless())?;
        let offscreen = OffscreenTarget::new(&ctx, physical.width, physical.height)?;
        let renderer = GpuRenderer::new(&ctx);
        let text_engine = Arc::new(JianTextEngine::new());
        let painter = PainterSceneAdapter::with_shared_text_engine(
            logical_w,
            logical_h,
            dpr,
            Arc::clone(&text_engine),
        )
        .with_baseline_text_origin(true);

        Ok(Self {
            ctx,
            surface: SurfaceSlot::new(),
            offscreen: Some(offscreen),
            renderer,
            painter,
            text_engine,
            browser_text: browser_text::BrowserText::new(),
            a11y_announcements: LiveAnnounceQueue::default(),
            imported_families: Vec::new(),
            clear_color: Color::rgb_u8(24, 24, 27),
            dpr,
            logical_w,
            logical_h,
            frames_presented: 0,
            last_error: None,
            repaint_hook: None,
        })
    }

    pub fn logical_size(&self) -> (f32, f32) {
        (self.logical_w as f32, self.logical_h as f32)
    }

    pub fn dpr(&self) -> f32 {
        self.dpr
    }

    pub fn capabilities(&self) -> &AdapterCapabilities {
        self.ctx.capabilities()
    }

    /// Human-readable active `wgpu` backend name (`"webgpu"`, `"webgl2"`, etc.).
    pub fn backend_name(&self) -> &'static str {
        match self.ctx.capabilities().backend {
            jian_gpu::wgpu::Backend::BrowserWebGpu => "webgpu",
            jian_gpu::wgpu::Backend::Gl => "webgl2",
            jian_gpu::wgpu::Backend::Metal => "metal",
            jian_gpu::wgpu::Backend::Vulkan => "vulkan",
            jian_gpu::wgpu::Backend::Dx12 => "dx12",
            _ => "wgpu",
        }
    }

    pub fn frames_presented(&self) -> u64 {
        self.frames_presented
    }

    pub fn last_error(&self) -> Option<&WgpuWebError> {
        self.last_error.as_ref()
    }

    pub fn text_engine(&self) -> &Arc<JianTextEngine> {
        &self.text_engine
    }

    pub fn set_clear_color(&mut self, color: Color) {
        self.clear_color = color;
    }

    pub fn detach_surface(&mut self) {
        self.surface.detach_surface();
    }

    pub fn resize_for_display(&mut self, logical_w: u32, logical_h: u32, dpr: f32) {
        self.logical_w = logical_w.max(1);
        self.logical_h = logical_h.max(1);
        self.dpr = sanitize_dpr(dpr);
        let physical = surface::compute_physical_size(self.logical_w, self.logical_h, self.dpr);
        self.painter = PainterSceneAdapter::with_shared_text_engine(
            self.logical_w,
            self.logical_h,
            self.dpr,
            Arc::clone(&self.text_engine),
        )
        .with_baseline_text_origin(true);

        if self.surface.is_attached() {
            if let Err(err) = self.surface.resize(&self.ctx, physical, self.dpr) {
                self.last_error = Some(WgpuWebError::Gpu(err));
            }
        } else if self.offscreen.is_some() {
            match OffscreenTarget::new(&self.ctx, physical.width, physical.height) {
                Ok(target) => self.offscreen = Some(target),
                Err(err) => self.last_error = Some(WgpuWebError::Gpu(err)),
            }
        }
    }

    pub fn register_system_font(&mut self, _family: &str, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return false;
        }
        self.text_engine.register_font_bytes(bytes.to_vec());
        true
    }

    pub fn register_imported_font(&mut self, family: &str, bytes: &[u8]) -> bool {
        if family.is_empty() || bytes.is_empty() {
            return false;
        }
        self.text_engine.register_font_bytes(bytes.to_vec());
        let _ = jian_text::register_imported_font(bytes.to_vec());
        if !self.imported_families.iter().any(|f| f == family) {
            self.imported_families.push(family.to_string());
        }
        true
    }

    pub fn register_imported_font_from_bytes(&mut self, bytes: &[u8]) -> Option<String> {
        let meta = jian_text::parse_font_meta(bytes).ok()?;
        let family = meta.family;
        self.register_imported_font(&family, bytes)
            .then_some(family)
    }

    pub fn register_bundled_font(&mut self, _family: &str, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return false;
        }
        self.text_engine.register_font_bytes(bytes.to_vec());
        true
    }

    pub fn imported_family_list(&self) -> Vec<String> {
        self.imported_families.clone()
    }

    pub fn remove_imported_font(&mut self, family: &str) {
        self.imported_families.retain(|f| f != family);
        let _ = jian_text::remove_imported_font(family);
    }

    /// `jian-render`'s `GpuImageCache` decodes PNG/JPEG/GIF/WebP in pure Rust on upload.
    pub fn drain_pending_decodes(&mut self, _max: usize) -> usize {
        0
    }

    /// Enqueue a screen-reader live-region announcement via `jian-a11y`.
    pub fn enqueue_a11y_announcement(
        &mut self,
        politeness: LivePoliteness,
        message: impl Into<String>,
    ) {
        match politeness {
            LivePoliteness::Polite => {
                self.a11y_announcements.announce_polite(message);
            }
            LivePoliteness::Assertive => {
                self.a11y_announcements.announce_assertive(message);
            }
        }
    }

    /// Drain pending `jian-a11y` live announcements for DOM mirror delivery.
    pub fn drain_a11y_announcements(&mut self) -> Vec<LiveAnnouncement> {
        self.a11y_announcements.drain()
    }

    /// Read back tightly-packed premultiplied sRGB RGBA8 pixels in headless test mode.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn readback_offscreen_rgba8(&self) -> Result<Vec<u8>, WgpuWebError> {
        let target = self
            .offscreen
            .as_ref()
            .ok_or(WgpuWebError::UnsupportedOnHost("no offscreen target"))?;
        Ok(target.readback_rgba8(&self.ctx)?)
    }

    /// Callback that schedules a repaint on the host's frame loop. It runs
    /// the moment the GPU reports the device lost, so the next frame starts
    /// recovery without waiting for unrelated input, and again once the
    /// rebuilt context is ready to draw.
    pub fn set_repaint_hook(&mut self, hook: fn()) {
        self.repaint_hook = Some(hook);
        self.arm_device_lost_notifier();
        #[cfg(target_arch = "wasm32")]
        self.recovery.set_repaint_hook(hook);
    }

    fn arm_device_lost_notifier(&self) {
        if let Some(hook) = self.repaint_hook {
            self.ctx.set_device_lost_notifier(std::sync::Arc::new(hook));
        }
    }

    /// Install a rebuilt context and decide whether this frame may touch the
    /// GPU. Returns `false` when the frame must be skipped.
    #[cfg(target_arch = "wasm32")]
    fn prepare_gpu_for_frame(&mut self) -> bool {
        if let Some(rebuilt) = self.recovery.take_ready() {
            match rebuilt {
                Ok((ctx, slot)) => {
                    self.ctx = ctx;
                    self.arm_device_lost_notifier();
                    self.surface = slot;
                    // The canvas may have been resized while the rebuild ran.
                    let physical =
                        surface::compute_physical_size(self.logical_w, self.logical_h, self.dpr);
                    if let Err(err) = self.surface.resize(&self.ctx, physical, self.dpr) {
                        self.last_error = Some(WgpuWebError::Gpu(err));
                    }
                    // Every GPU cache belonged to the dead device.
                    self.renderer = GpuRenderer::new(&self.ctx);
                    self.recovery.finish(true);
                }
                Err(err) => {
                    self.last_error = Some(err);
                    self.recovery.finish(false);
                }
            }
        }
        match self.recovery.gate(self.ctx.is_device_lost()) {
            recovery::FrameGate::Render => true,
            recovery::FrameGate::Skip => false,
            recovery::FrameGate::StartRecovery => {
                self.surface.detach_surface();
                let physical =
                    surface::compute_physical_size(self.logical_w, self.logical_h, self.dpr);
                self.recovery.start(physical, self.dpr);
                false
            }
        }
    }

    pub(super) fn present_frame(&mut self) {
        let scene = self.painter.take_scene();
        #[cfg(target_arch = "wasm32")]
        if !self.prepare_gpu_for_frame() {
            return;
        }
        let res = if self.surface.is_attached() {
            surface::render_scene_to_surface(
                &self.ctx,
                &mut self.surface,
                &mut self.renderer,
                &scene,
            )
        } else if let Some(target) = self.offscreen.as_ref() {
            self.renderer
                .render_to_offscreen(&self.ctx, target, &scene)
                .map_err(WgpuWebError::Render)
        } else {
            Ok(())
        };

        match res {
            Ok(()) => {
                self.frames_presented = self.frames_presented.wrapping_add(1);
                self.last_error = None;
            }
            Err(err) => {
                #[cfg(target_arch = "wasm32")]
                if recovery::is_loss_error(&err) {
                    self.recovery.on_frame_lost();
                }
                self.last_error = Some(err);
            }
        }
    }
}

/// Async browser initializer resolving `<canvas>` by DOM id and initializing
/// WebGPU primary + WebGL2 fallback via [`WgpuWebBackend`].
pub async fn init_wgpu_backend(
    canvas_id: &str,
    dpr: f32,
    logical_w: u32,
    logical_h: u32,
) -> Result<WgpuWebBackend, WgpuWebError> {
    #[cfg(target_arch = "wasm32")]
    {
        let (_, _, canvas) = surface::resolve_canvas_element(canvas_id)?;
        WgpuWebBackend::init_for_canvas(&canvas, dpr, logical_w, logical_h).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (canvas_id, dpr, logical_w, logical_h);
        Err(WgpuWebError::UnsupportedOnHost(
            "init_wgpu_backend requires wasm32 browser DOM",
        ))
    }
}

fn sanitize_dpr(dpr: f32) -> f32 {
    if dpr.is_finite() && dpr > 0.0 {
        dpr.max(0.25)
    } else {
        1.0
    }
}

//! Pure-Rust `wgpu` mobile rendering engine for `op-engine-ffi`
//! (`--no-default-features --features wgpu-backend`).
//!
//! Renders OpenPencil documents through the exact shared
//! [`op_editor_ui::widgets::canvas_viewport_paint`] painter into
//! [`jian_render::PainterSceneAdapter`], presenting onto:
//! - HarmonyOS NEXT `OHNativeWindow*` via `jian_gpu::SurfaceSlot::attach_ohos_surface`
//! - Android `ANativeWindow*` via `AndroidNdkWindowHandle`
//! - iOS / macOS `CAMetalLayer*` via `wgpu::SurfaceTargetUnsafe::CoreAnimationLayer`
//! - Headless CPU readback / thumbnails via `jian_render::offscreen::OffscreenRenderer`
//!
//! Zero `skia-safe`, zero `skia-bindings`, zero `jian-skia`.

use std::ffi::c_void;
use std::rc::Rc;
use std::sync::{Arc, Once};

use jian_core::layout::measure::MeasureBackend;
#[cfg(any(target_os = "macos", target_os = "ios"))]
use jian_gpu::{wgpu, SurfaceFormat};
use jian_gpu::{GpuConfig, GpuContext, GpuError, PhysicalSize, SurfaceSlot};
use jian_render::offscreen::{OffscreenConfig, OffscreenRenderError, OffscreenRenderer};
use jian_render::{
    Color4, GpuRenderer, JianTextEngine, PainterSceneAdapter, RenderError, RenderScene,
};
use op_editor_ui::layout_scene::SceneNode;
use op_editor_ui::widgets::{canvas_viewport_paint, PaintCx};
use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use op_pen_loader::{MeasureBackendFactory, MeasureBackendKind};
use thiserror::Error;

use crate::error::{FfiError, FfiResult};
use crate::input::viewport_cull;
use crate::lifecycle::Session;
use crate::OpStatus;

/// Neutral viewer backdrop matching `render.rs::BACKDROP`.
const BACKDROP: Color = Color::rgb_u8(245, 245, 247);
/// Tap-selection highlight stroke matching `render.rs::SELECTION_COLOR`.
const SELECTION_COLOR: Color = Color::rgb_u8(79, 70, 229);
const SELECTION_STROKE: f32 = 2.0;

/// Structured errors produced by the pure-Rust `wgpu` mobile engine.
#[derive(Debug, Error)]
pub enum WgpuMobileError {
    #[error("native surface handle must not be null")]
    NullSurfaceHandle,
    #[error("no wgpu surface is attached (call op_attach_surface)")]
    SurfaceNotAttached,
    #[error("wgpu GPU error: {0}")]
    Gpu(#[from] GpuError),
    #[error("wgpu render error: {0}")]
    Render(#[from] RenderError),
    #[error("wgpu offscreen render error: {0}")]
    Offscreen(#[from] OffscreenRenderError),
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[error("wgpu surface attach failed: {0}")]
    SurfaceAttach(String),
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        all(target_os = "linux", target_env = "ohos")
    )))]
    #[error("wgpu native window attachment is unsupported on this target")]
    UnsupportedTarget,
}

impl From<WgpuMobileError> for FfiError {
    fn from(err: WgpuMobileError) -> Self {
        let status = match &err {
            WgpuMobileError::NullSurfaceHandle => OpStatus::InvalidArg,
            WgpuMobileError::SurfaceNotAttached => OpStatus::NotReady,
            #[cfg(not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "android",
                all(target_os = "linux", target_env = "ohos")
            )))]
            WgpuMobileError::UnsupportedTarget => OpStatus::NotReady,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            WgpuMobileError::SurfaceAttach(_) => OpStatus::GpuError,
            WgpuMobileError::Gpu(_)
            | WgpuMobileError::Render(_)
            | WgpuMobileError::Offscreen(_) => OpStatus::GpuError,
        };
        FfiError::new(status, err.to_string())
    }
}

/// Process-global `op-pen-loader` measurement factory backed by `jian-text`.
struct JianTextMeasureFactory;

impl MeasureBackendFactory for JianTextMeasureFactory {
    fn kind(&self) -> MeasureBackendKind {
        MeasureBackendKind::JianText
    }

    fn create_backend(&self) -> Rc<dyn MeasureBackend> {
        Rc::new(jian_text::JianMeasure::new())
    }

    fn font_generation(&self) -> u64 {
        jian_text::font_generation()
    }
}

/// Idempotently install `jian-text` measurement into `op-pen-loader` so
/// `--no-default-features --features wgpu-backend` shapes text with real
/// `parley` + `fontique` metrics and zero Skia.
pub(crate) fn install_jian_text_measure_once() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = op_pen_loader::install_measure_backend_factory(Arc::new(JianTextMeasureFactory));
    });
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
struct AppleMetalSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    view_format: SurfaceFormat,
    physical_size: PhysicalSize,
    msaa_view: Option<wgpu::TextureView>,
    _msaa_tex: Option<wgpu::Texture>,
    ds_view: wgpu::TextureView,
    _ds_tex: wgpu::Texture,
    sample_count: u32,
}

/// Lazily-initialized GPU state owned by [`WgpuMobileEngine`] and retained
/// across `suspend` / `resume` transitions.
struct WgpuGpuRuntime {
    offscreen: OffscreenRenderer,
    surface_renderer: GpuRenderer,
    surface_slot: SurfaceSlot,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    apple_surface: Option<AppleMetalSurface>,
}

impl WgpuGpuRuntime {
    fn new(text_engine: Arc<JianTextEngine>) -> Result<Self, WgpuMobileError> {
        let mut config = GpuConfig::headless();
        config.label = "op-engine-ffi-wgpu".to_owned();
        let ctx = GpuContext::new_headless(config)?;
        let surface_renderer = GpuRenderer::new(&ctx);
        let offscreen = OffscreenRenderer::from_context(ctx).with_text_engine(text_engine);
        Ok(Self {
            offscreen,
            surface_renderer,
            surface_slot: SurfaceSlot::new(),
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            apple_surface: None,
        })
    }

    fn detach_surface(&mut self) {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            self.apple_surface = None;
        }
        self.surface_slot.detach_surface();
    }

    /// Attach `CAMetalLayer*` (macOS/iOS), `ANativeWindow*` (Android), or
    /// `OHNativeWindow*` (HarmonyOS NEXT).
    unsafe fn attach_surface(
        &mut self,
        handle: *mut c_void,
        physical: (u32, u32),
        dpr: f32,
    ) -> Result<(), WgpuMobileError> {
        if handle.is_null() {
            return Err(WgpuMobileError::NullSurfaceHandle);
        }
        self.detach_surface();
        let size = PhysicalSize::new(physical.0.max(1), physical.1.max(1));
        let ctx = self.offscreen.context();

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            // SAFETY: caller guarantees `CAMetalLayer*` outlives `detach_surface`.
            let surface = unsafe {
                ctx.instance()
                    .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(handle))
            }
            .map_err(|err| WgpuMobileError::SurfaceAttach(err.to_string()))?;
            let caps = surface.get_capabilities(ctx.adapter());
            let (surface_format, view_format, view_formats) =
                jian_gpu::select_surface_format(&caps)?;
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                format: surface_format,
                width: size.width,
                height: size.height,
                present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 2,
                alpha_mode: caps
                    .alpha_modes
                    .first()
                    .copied()
                    .unwrap_or(wgpu::CompositeAlphaMode::Auto),
                view_formats,
            };
            surface.configure(ctx.device(), &config);
            let sample_count = ctx.capabilities().msaa_sample_count;
            let (msaa_tex, msaa_view, ds_tex, ds_view) = create_aux_attachments(
                ctx.device(),
                size.width,
                size.height,
                view_format.to_wgpu(),
                sample_count,
            );
            self.apple_surface = Some(AppleMetalSurface {
                surface,
                config,
                view_format,
                physical_size: size,
                msaa_view,
                _msaa_tex: msaa_tex,
                ds_view,
                _ds_tex: ds_tex,
                sample_count,
            });
            let _ = dpr;
            Ok(())
        }

        #[cfg(target_os = "android")]
        {
            use jian_gpu::raw_window_handle::{
                AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
            };
            let ptr = std::ptr::NonNull::new(handle).ok_or(WgpuMobileError::NullSurfaceHandle)?;
            let win = RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(ptr));
            let disp = RawDisplayHandle::Android(AndroidDisplayHandle::new());
            // SAFETY: caller guarantees `ANativeWindow*` outlives `detach_surface`.
            unsafe {
                self.surface_slot
                    .attach_surface(ctx, win, disp, size, dpr.max(0.25))?;
            }
            Ok(())
        }

        #[cfg(all(target_os = "linux", target_env = "ohos"))]
        {
            // SAFETY: caller guarantees `OHNativeWindow*` outlives `detach_surface`.
            unsafe {
                self.surface_slot
                    .attach_ohos_surface(ctx, handle, size, dpr.max(0.25))?;
            }
            Ok(())
        }

        #[cfg(not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "android",
            all(target_os = "linux", target_env = "ohos")
        )))]
        {
            let _ = (ctx, size, dpr);
            Err(WgpuMobileError::UnsupportedTarget)
        }
    }

    fn resize(&mut self, physical: (u32, u32), dpr: f32) {
        let size = PhysicalSize::new(physical.0.max(1), physical.1.max(1));
        let ctx = self.offscreen.context();

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let Some(apple) = self.apple_surface.as_mut() {
            if apple.physical_size != size {
                apple.physical_size = size;
                apple.config.width = size.width;
                apple.config.height = size.height;
                apple.surface.configure(ctx.device(), &apple.config);
                let (msaa_tex, msaa_view, ds_tex, ds_view) = create_aux_attachments(
                    ctx.device(),
                    size.width,
                    size.height,
                    apple.view_format.to_wgpu(),
                    apple.sample_count,
                );
                apple._msaa_tex = msaa_tex;
                apple.msaa_view = msaa_view;
                apple._ds_tex = ds_tex;
                apple.ds_view = ds_view;
            }
            return;
        }

        if self.surface_slot.is_attached() {
            let _ = self.surface_slot.resize(ctx, size, dpr.max(0.25));
        }
    }

    fn present_scene(&mut self, scene: &RenderScene) -> Result<bool, WgpuMobileError> {
        let ctx = self.offscreen.context();
        self.surface_renderer.sync_epoch(ctx);

        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if let Some(apple) = self.apple_surface.as_mut() {
            let frame = match apple.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(tex)
                | wgpu::CurrentSurfaceTexture::Suboptimal(tex) => tex,
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    return Ok(false)
                }
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    apple.surface.configure(ctx.device(), &apple.config);
                    return Ok(false);
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    return Err(WgpuMobileError::SurfaceAttach(
                        "swapchain validation failure".to_owned(),
                    ));
                }
            };
            let target_view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(apple.view_format.to_wgpu()),
                ..Default::default()
            });
            let (render_view, resolve_view) = match apple.msaa_view.as_ref() {
                Some(msaa) => (msaa, Some(&target_view)),
                None => (&target_view, None),
            };
            self.surface_renderer.render_to_views(
                ctx,
                &frame.texture,
                &target_view,
                render_view,
                resolve_view,
                &apple.ds_view,
                (apple.physical_size.width, apple.physical_size.height),
                apple.view_format.to_wgpu(),
                apple.sample_count,
                scene,
            )?;
            frame.present();
            return Ok(true);
        }

        if !self.surface_slot.is_attached() {
            return Err(WgpuMobileError::SurfaceNotAttached);
        }
        let acquired = match self.surface_slot.acquire_frame(ctx) {
            Ok(frame) => frame,
            Err(GpuError::SurfaceTimeout | GpuError::SurfaceOutdated | GpuError::SurfaceLost) => {
                return Ok(false)
            }
            Err(err) => return Err(WgpuMobileError::Gpu(err)),
        };
        let ds_view = self
            .surface_slot
            .depth_stencil_view()
            .ok_or(WgpuMobileError::SurfaceNotAttached)?;
        let (render_view, resolve_view) = match self.surface_slot.msaa_view() {
            Some(msaa) => (msaa, Some(&acquired.color_view)),
            None => (&acquired.color_view, None),
        };
        let render_res = self.surface_renderer.render_to_views(
            ctx,
            &acquired.output.texture,
            &acquired.color_view,
            render_view,
            resolve_view,
            ds_view,
            (acquired.physical_size.width, acquired.physical_size.height),
            acquired.view_format.to_wgpu(),
            self.surface_slot.sample_count(),
            scene,
        );
        if render_res.is_ok() {
            acquired.present();
        }
        render_res?;
        Ok(true)
    }

    fn render_cpu_rgba8(
        &mut self,
        logical_w: u32,
        logical_h: u32,
        dpr: f32,
        scene: &RenderScene,
    ) -> Result<Vec<u8>, WgpuMobileError> {
        let cfg = OffscreenConfig::new(logical_w.max(1), logical_h.max(1))
            .with_dpr(dpr.max(0.25))
            .with_clear_color(scene.clear_color)
            .with_sample_count(4);
        let frame = self.offscreen.render_scene(&cfg, scene)?;
        Ok(frame.rgba8)
    }
}

/// Pure-Rust `wgpu` engine owned by [`Session`] when built with `wgpu-backend`.
pub(crate) struct WgpuMobileEngine {
    text_engine: Arc<JianTextEngine>,
    gpu: Option<WgpuGpuRuntime>,
}

impl WgpuMobileEngine {
    pub(crate) fn new() -> Self {
        install_jian_text_measure_once();
        Self {
            text_engine: Arc::new(JianTextEngine::new()),
            gpu: None,
        }
    }

    pub(crate) fn text_engine(&self) -> &Arc<JianTextEngine> {
        &self.text_engine
    }

    fn ensure_gpu(&mut self) -> Result<&mut WgpuGpuRuntime, WgpuMobileError> {
        if self.gpu.is_none() {
            self.gpu = Some(WgpuGpuRuntime::new(Arc::clone(&self.text_engine))?);
        }
        Ok(self.gpu.as_mut().expect("gpu runtime initialized"))
    }

    pub(crate) unsafe fn attach_surface(
        &mut self,
        handle: *mut c_void,
        physical: (u32, u32),
        dpr: f32,
    ) -> FfiResult<()> {
        let gpu = self.ensure_gpu()?;
        // SAFETY: caller upholds borrowed native window lifetime contract.
        unsafe { gpu.attach_surface(handle, physical, dpr) }?;
        Ok(())
    }

    pub(crate) fn detach_surface(&mut self) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.detach_surface();
        }
    }

    pub(crate) fn resize(&mut self, physical: (u32, u32), dpr: f32) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.resize(physical, dpr);
        }
    }
}

/// Record the active OpenPencil page + selection overlay (or full editor chrome
/// when `editor` is enabled) into a [`RenderScene`] using [`PainterSceneAdapter`].
pub(crate) fn record_session_scene(
    session: &mut Session,
    text_engine: Arc<JianTextEngine>,
    logical_w: u32,
    logical_h: u32,
    dpr: f32,
) -> RenderScene {
    let mut adapter = PainterSceneAdapter::with_shared_text_engine(
        logical_w.max(1),
        logical_h.max(1),
        dpr.max(0.25),
        text_engine,
    )
    .with_baseline_text_origin(true);

    #[cfg(feature = "editor")]
    {
        let (usable_w, usable_h) = session.editor_viewport();
        let insets = session.insets;
        let fold_preview = session.fold_preview;
        if let Some(host) = session.editor.as_mut() {
            let root_background =
                op_editor_ui::widgets::editor_state_ext::theme_for(&host.editor_state().editor_ui)
                    .background;
            adapter.set_clear_color(root_background);
            adapter.begin_frame();
            if !host.preview_slideshow_active() {
                let (top_band, bottom_band) =
                    op_editor_ui::widgets::mobile_chrome::safe_area_band_colors(
                        host.editor_state(),
                    );
                let full_w = usable_w + insets.left + insets.right;
                if let (Some(color), true) = (top_band, insets.top > 0.0) {
                    adapter.fill_rect(Rect::xywh(0.0, 0.0, full_w, insets.top), color);
                }
                if let (Some(color), true) = (bottom_band, insets.bottom > 0.0) {
                    adapter.fill_rect(
                        Rect::xywh(0.0, insets.top + usable_h, full_w, insets.bottom),
                        color,
                    );
                }
            }
            adapter.save();
            if insets.left > 0.0 || insets.top > 0.0 {
                adapter.translate(Point2D::new(insets.left, insets.top));
            }
            if !host.preview_slideshow_active() {
                crate::render::paint_editor_side_bands(
                    &mut adapter,
                    host.editor_state(),
                    insets,
                    usable_w,
                    usable_h,
                );
            }
            let editor_rect = Rect::xywh(0.0, 0.0, usable_w, usable_h);
            if fold_preview.is_some() {
                adapter.save();
                adapter.clip_rect(editor_rect);
            }
            adapter.fill_rect(editor_rect, Color::BLACK);
            host.paint(&mut adapter, usable_w, usable_h);
            if let Some(preview) = fold_preview {
                adapter.restore();
                adapter.translate(Point2D::new(-insets.left, -insets.top));
                crate::render::paint_fold_preview(&mut adapter, host, preview);
            }
            adapter.restore();
            adapter.end_frame();
            let mut scene = adapter.take_scene();
            scene.clear_color = Color4::from_widget_color(root_background);
            return scene;
        }
    }

    adapter.set_clear_color(BACKDROP);
    adapter.begin_frame();

    let origin = session.viewport_origin;
    let zoom = session.zoom;
    let logical = session.safe_area_viewport();
    let (insets_left, insets_top) = (session.insets.left, session.insets.top);
    let cull = viewport_cull(origin, zoom, logical);
    let edit_caret = crate::text::paint_edit_caret(session);

    adapter.save();
    if insets_left > 0.0 || insets_top > 0.0 {
        adapter.translate(Point2D::new(insets_left, insets_top));
    }
    adapter.clip_rect(Rect {
        origin: Point2D::ZERO,
        size: Point2D::new(logical.0, logical.1),
    });
    adapter.fill_rect(
        Rect {
            origin: Point2D::ZERO,
            size: Point2D::new(logical.0, logical.1),
        },
        BACKDROP,
    );
    if let Some(page) = session.scene.active_page() {
        {
            let mut cx = PaintCx {
                backend: &mut adapter,
            };
            canvas_viewport_paint::paint_scene_page_with_options(
                &mut cx, page, origin, zoom, cull, edit_caret,
            );
        }
        if let Some(id) = session.selected.as_deref() {
            if let Some(node) = crate::render::find_node(&page.children, id) {
                paint_selection_overlay(&mut adapter, node, origin, zoom);
            }
        }
    }
    adapter.restore();
    adapter.end_frame();
    let mut scene = adapter.take_scene();
    scene.clear_color = Color4::from_widget_color(BACKDROP);
    scene
}

/// Present one GPU frame for `session` onto its attached native swapchain.
pub(crate) fn render_gpu_frame(session: &mut Session) -> FfiResult<bool> {
    let logical_w = session.logical.0.round().max(1.0) as u32;
    let logical_h = session.logical.1.round().max(1.0) as u32;
    let dpr = session.dpr.max(0.25);
    let text_engine = Arc::clone(session.wgpu_engine.text_engine());
    let scene = record_session_scene(session, text_engine, logical_w, logical_h, dpr);
    let gpu = session
        .wgpu_engine
        .gpu
        .as_mut()
        .ok_or(WgpuMobileError::SurfaceNotAttached)?;
    if (dpr - 1.0).abs() > 1e-4 {
        let mut scaled = RenderScene::new(scene.clear_color);
        scaled.save();
        scaled.concat_transform(jian_render::Affine2D::scale(dpr, dpr));
        scaled.ops.extend(scene.ops);
        scaled.restore();
        Ok(gpu.present_scene(&scaled)?)
    } else {
        Ok(gpu.present_scene(&scene)?)
    }
}

/// Render one tightly-packed RGBA8888 CPU frame for `session` via
/// [`jian_render::offscreen::OffscreenRenderer`].
pub(crate) fn render_cpu_frame(
    session: &mut Session,
    physical_width: i32,
    physical_height: i32,
) -> FfiResult<Vec<u8>> {
    let pw = physical_width.max(1) as u32;
    let ph = physical_height.max(1) as u32;
    let dpr = session.dpr.max(0.25);
    let logical_w = ((pw as f32) / dpr).round().max(1.0) as u32;
    let logical_h = ((ph as f32) / dpr).round().max(1.0) as u32;
    let text_engine = Arc::clone(session.wgpu_engine.text_engine());
    let scene = record_session_scene(session, text_engine, logical_w, logical_h, dpr);
    let gpu = session.wgpu_engine.ensure_gpu()?;
    // Render directly at the exact requested physical size so `row_bytes * height`
    // always matches the caller's ABI buffer dimensions without rounding drift.
    let mut scaled = RenderScene::new(scene.clear_color);
    if (dpr - 1.0).abs() > 1e-4 {
        scaled.save();
        scaled.concat_transform(jian_render::Affine2D::scale(dpr, dpr));
        scaled.ops.extend(scene.ops);
        scaled.restore();
    } else {
        scaled = scene;
    }
    Ok(gpu.render_cpu_rgba8(pw, ph, 1.0, &scaled)?)
}

fn paint_selection_overlay(
    frame: &mut PainterSceneAdapter,
    node: &SceneNode,
    origin: Point2D,
    zoom: f32,
) {
    let world = Rect {
        origin: Point2D::new(
            origin.x + node.bounds.origin.x * zoom,
            origin.y + node.bounds.origin.y * zoom,
        ),
        size: Point2D::new(node.bounds.size.x * zoom, node.bounds.size.y * zoom),
    };
    let radius = node.corner_radius * zoom;
    if radius > 0.5 {
        frame.stroke_round_rect(world, radius, SELECTION_COLOR, SELECTION_STROKE);
    } else {
        frame.stroke_rect(world, SELECTION_COLOR, SELECTION_STROKE);
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn create_aux_attachments(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    color_format: wgpu::TextureFormat,
    sample_count: u32,
) -> (
    Option<wgpu::Texture>,
    Option<wgpu::TextureView>,
    wgpu::Texture,
    wgpu::TextureView,
) {
    let (msaa_tex, msaa_view) = if sample_count > 1 {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("op-ffi-wgpu-msaa"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format: color_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (Some(tex), Some(view))
    } else {
        (None, None)
    };
    let ds_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("op-ffi-wgpu-ds"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth24PlusStencil8,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let ds_view = ds_tex.create_view(&wgpu::TextureViewDescriptor::default());
    (msaa_tex, msaa_view, ds_tex, ds_view)
}

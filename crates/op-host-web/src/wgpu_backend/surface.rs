//! Swapchain surface attachment (`<canvas>` via `WebCanvasWindowHandle`) and
//! frame presentation helpers for [`crate::wgpu_backend::WgpuWebBackend`].

use jian_gpu::{GpuContext, GpuError, PhysicalSize, SurfaceSlot};
use jian_render::{GpuRenderer, RenderScene};

use super::WgpuWebError;

/// Attach a browser `<canvas>` element to `slot` using `raw-window-handle`'s
/// `WebCanvasWindowHandle` + `WebDisplayHandle`.
///
/// The pointer to `&wasm_bindgen::JsValue` is only dereferenced synchronously
/// inside `wgpu::Instance::create_surface_unsafe` (which clones the JS handle
/// immediately), so borrowing the stack slot for the duration of the call is
/// sound on `wasm32`.
#[cfg(target_arch = "wasm32")]
pub(super) fn attach_html_canvas(
    slot: &mut SurfaceSlot,
    ctx: &GpuContext,
    canvas: &web_sys::HtmlCanvasElement,
    physical_size: PhysicalSize,
    dpr: f32,
) -> Result<(), WgpuWebError> {
    use jian_gpu::raw_window_handle::{
        RawDisplayHandle, RawWindowHandle, WebCanvasWindowHandle, WebDisplayHandle,
    };
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use wasm_bindgen::JsValue;

    let js_val: &JsValue = canvas.as_ref();
    let ptr = NonNull::from(js_val).cast::<c_void>();
    let win_handle = RawWindowHandle::WebCanvas(WebCanvasWindowHandle::new(ptr));
    let disp_handle = RawDisplayHandle::Web(WebDisplayHandle::new());

    // SAFETY: `js_val` points to a valid live `HtmlCanvasElement` JsValue for the
    // synchronous duration of `create_surface_unsafe`, where `wgpu` clones it.
    unsafe {
        slot.attach_surface(ctx, win_handle, disp_handle, physical_size, dpr)?;
    }
    Ok(())
}

/// Present `scene` onto an attached [`SurfaceSlot`], auto-reconfiguring once on
/// `SurfaceOutdated` so browser resizes never drop a frame.
pub(super) fn render_scene_to_surface(
    ctx: &GpuContext,
    slot: &mut SurfaceSlot,
    renderer: &mut GpuRenderer,
    scene: &RenderScene,
) -> Result<(), WgpuWebError> {
    let frame = match slot.acquire_frame(ctx) {
        Ok(frame) => frame,
        Err(GpuError::SurfaceOutdated) => {
            if let Some(size) = slot.physical_size() {
                let dpr = slot.dpr();
                slot.resize(ctx, size, dpr)?;
            }
            slot.acquire_frame(ctx)?
        }
        Err(err) => return Err(WgpuWebError::Gpu(err)),
    };

    let sample_count = slot.sample_count();
    let (render_view, resolve_view) = match slot.msaa_view() {
        Some(msaa) => (msaa, Some(&frame.color_view)),
        None => (&frame.color_view, None),
    };
    let ds_view = slot
        .depth_stencil_view()
        .ok_or(WgpuWebError::Gpu(GpuError::SurfaceDetached))?;

    renderer.render_to_views(
        ctx,
        &frame.output.texture,
        &frame.color_view,
        render_view,
        resolve_view,
        ds_view,
        (frame.physical_size.width, frame.physical_size.height),
        frame.view_format.to_wgpu(),
        sample_count,
        scene,
    )?;
    frame.present();
    Ok(())
}

/// Resolve an HTML `<canvas>` element by DOM id.
#[cfg(target_arch = "wasm32")]
pub(super) fn resolve_canvas_element(
    canvas_id: &str,
) -> Result<
    (
        web_sys::Window,
        web_sys::Document,
        web_sys::HtmlCanvasElement,
    ),
    WgpuWebError,
> {
    use wasm_bindgen::JsCast;

    let window = web_sys::window().ok_or(WgpuWebError::WindowUnavailable)?;
    let document = window.document().ok_or(WgpuWebError::DocumentUnavailable)?;
    let element = document
        .get_element_by_id(canvas_id)
        .ok_or_else(|| WgpuWebError::CanvasNotFound(canvas_id.to_string()))?;
    let canvas: web_sys::HtmlCanvasElement = element
        .dyn_into()
        .map_err(|_| WgpuWebError::NotCanvasElement(canvas_id.to_string()))?;
    Ok((window, document, canvas))
}

/// Compute clamped physical backing-store dimensions from logical CSS pixels and DPR.
pub(super) fn compute_physical_size(logical_w: u32, logical_h: u32, dpr: f32) -> PhysicalSize {
    let scale = if dpr.is_finite() && dpr > 0.0 {
        dpr.max(0.25)
    } else {
        1.0
    };
    let pw = ((logical_w.max(1) as f32) * scale).round().max(1.0) as u32;
    let ph = ((logical_h.max(1) as f32) * scale).round().max(1.0) as u32;
    PhysicalSize::new(pw, ph)
}

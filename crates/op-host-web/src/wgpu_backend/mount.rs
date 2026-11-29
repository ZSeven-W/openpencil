//! Standalone zero-CanvasKit `mount_wgpu` entry point (`WgpuWebShell`) wiring
//! `WgpuWebBackend` + `SpatialAriaMirror` + `16px` `ImeInput` + mobile touch lock
//! and `MobileViewportObserver` directly on `<canvas>`.

use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use wasm_bindgen::prelude::*;

use super::WgpuWebBackend;
use crate::a11y_dom::A11yDomMirror;
use crate::event::touch::CANVAS_TOUCH_LOCK_CSS;
use crate::event::viewport_mobile::MobileViewportObserver;
use crate::ime_input::ImeInput;

/// Live standalone WebGPU/WebGL2 web shell handle (zero CanvasKit, zero Skia).
#[wasm_bindgen]
pub struct WgpuWebShell {
    backend: WgpuWebBackend,
    canvas: web_sys::HtmlCanvasElement,
    #[allow(dead_code)]
    a11y: Option<A11yDomMirror>,
    #[allow(dead_code)]
    ime: Option<ImeInput>,
    #[allow(dead_code)]
    mobile_viewport: Option<MobileViewportObserver>,
}

#[wasm_bindgen]
impl WgpuWebShell {
    /// Active GPU backend token (`"webgpu"`, `"webgl2"`, `"metal"`, etc.).
    pub fn backend_name(&self) -> String {
        self.backend.backend_name().to_string()
    }

    /// Number of frames presented since mount.
    pub fn frames_presented(&self) -> u64 {
        self.backend.frames_presented()
    }

    /// Resize the backing `<canvas>` and `wgpu` swapchain.
    pub fn resize(&mut self, logical_w: u32, logical_h: u32, dpr: f32) -> Result<(), JsValue> {
        let dpr = if dpr.is_finite() { dpr.max(1.0) } else { 1.0 };
        let pw = ((logical_w.max(1) as f32) * dpr).round().max(1.0) as u32;
        let ph = ((logical_h.max(1) as f32) * dpr).round().max(1.0) as u32;
        self.canvas.set_width(pw);
        self.canvas.set_height(ph);
        let style = format!("width: {logical_w}px; height: {logical_h}px; {CANVAS_TOUCH_LOCK_CSS}");
        let _ = self.canvas.set_attribute("style", &style);
        self.backend.resize_for_display(logical_w, logical_h, dpr);
        Ok(())
    }

    /// Paint a crisp verification frame directly through `WgpuWebBackend`.
    pub fn paint_frame(&mut self) -> Result<(), JsValue> {
        let (w, h) = self.backend.logical_size();
        self.backend.begin_frame();
        self.backend
            .fill_rect(Rect::xywh(0.0, 0.0, w, h), Color::rgb_u8(20, 22, 28));
        self.backend.fill_round_rect_linear_gradient(
            Rect::xywh(24.0, 24.0, (w - 48.0).max(64.0), 56.0),
            12.0,
            &[
                (0.0, Color::rgb_u8(59, 130, 246)),
                (1.0, Color::rgb_u8(139, 92, 246)),
            ],
            0.0,
            1.0,
        );
        self.backend.stroke_line(
            Point2D::new(24.0, 96.0),
            Point2D::new((w - 24.0).max(48.0), 96.0),
            Color::rgba_u8(255, 255, 255, 0.16),
            1.0,
        );
        self.backend.end_frame();
        if let Some(err) = self.backend.last_error() {
            return Err(JsValue::from_str(&err.to_string()));
        }
        Ok(())
    }

    /// Explicitly detach the swapchain surface while keeping the GPU context clean.
    pub fn detach(&mut self) {
        self.backend.detach_surface();
    }
}

/// Standalone zero-CanvasKit mount entry (`?renderer=wgpu` or `--features web,wgpu-backend`).
///
/// Wires `WgpuWebBackend` (WebGPU primary + WebGL2 fallback) on `canvas_id`
/// alongside `SpatialAriaMirror`, the `16px` iOS-safe `ImeInput` proxy, mobile
/// CSS touch-action lock, and `MobileViewportObserver`.
#[wasm_bindgen]
pub async fn mount_wgpu(canvas_id: String) -> Result<WgpuWebShell, JsValue> {
    console_error_panic_hook::set_once();

    #[cfg(target_arch = "wasm32")]
    {
        let (window, document, canvas) = super::surface::resolve_canvas_element(&canvas_id)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;

        let css_w = window
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or_else(|| canvas.client_width().max(1) as f64)
            .round()
            .max(1.0) as u32;
        let css_h = window
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or_else(|| canvas.client_height().max(1) as f64)
            .round()
            .max(1.0) as u32;
        let dpr = (window.device_pixel_ratio() as f32).max(1.0);
        let dev_w = ((css_w as f32) * dpr).round().max(1.0) as u32;
        let dev_h = ((css_h as f32) * dpr).round().max(1.0) as u32;

        let style = format!("width: {css_w}px; height: {css_h}px; {CANVAS_TOUCH_LOCK_CSS}");
        let _ = canvas.set_attribute("style", &style);
        canvas.set_width(dev_w);
        canvas.set_height(dev_h);

        let backend = WgpuWebBackend::init_for_canvas(&canvas, dpr, css_w, css_h)
            .await
            .map_err(|e| JsValue::from_str(&e.to_string()))?;

        let a11y = A11yDomMirror::create(&canvas);
        let ime = ImeInput::create(&canvas);
        let mobile_viewport = MobileViewportObserver::create(&window, &document).ok();

        let mut shell = WgpuWebShell {
            backend,
            canvas,
            a11y,
            ime,
            mobile_viewport,
        };
        shell.paint_frame()?;
        Ok(shell)
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = canvas_id;
        Err(JsValue::from_str(
            "mount_wgpu is only callable in a browser wasm32 runtime",
        ))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use jian_core::scene::Color as JianColor;
    use op_editor_ui::{Color, Point2D, Rect, RenderBackend, TextLayout};

    use super::super::WgpuWebBackend;

    #[test]
    fn headless_wgpu_web_backend_paints_primitives_gradients_text_and_resizes() {
        let mut backend =
            WgpuWebBackend::new_headless(1.0, 160, 120).expect("headless WgpuWebBackend");
        assert_eq!(backend.logical_size(), (160.0, 120.0));
        assert_eq!(backend.dpr(), 1.0);
        assert!(backend.capabilities().max_texture_dimension_2d >= 2048);

        backend.begin_frame();
        backend.fill_rect(
            Rect::xywh(0.0, 0.0, 160.0, 120.0),
            Color::rgb_u8(245, 246, 250),
        );
        backend.fill_round_rect(
            Rect::xywh(16.0, 16.0, 64.0, 44.0),
            8.0,
            Color::rgb_u8(220, 40, 60),
        );
        backend.fill_round_rect_linear_gradient(
            Rect::xywh(90.0, 16.0, 56.0, 44.0),
            6.0,
            &[
                (0.0, Color::rgb_u8(30, 120, 240)),
                (1.0, Color::rgb_u8(40, 210, 120)),
            ],
            0.0,
            1.0,
        );
        let text = TextLayout::single_run(
            "WGPU",
            "Helvetica",
            16.0,
            JianColor::rgb(20, 24, 32),
            Point2D::ZERO,
        );
        backend.draw_text(&text, Point2D::new(16.0, 82.0));
        backend.end_frame();

        assert!(
            backend.last_error().is_none(),
            "err={:?}",
            backend.last_error()
        );
        assert_eq!(backend.frames_presented(), 1);

        let pixels = backend.readback_offscreen_rgba8().expect("rgba8 readback");
        assert_eq!(pixels.len(), 160 * 120 * 4);
        let sample = |x: u32, y: u32| {
            let i = ((y * 160 + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        let bg = sample(4, 4);
        assert!(bg[0] > 235 && bg[1] > 235 && bg[2] > 240, "bg={bg:?}");
        let red_card = sample(40, 36);
        assert!(red_card[0] > 205 && red_card[1] < 55, "red={red_card:?}");
        let grad_left = sample(96, 36);
        let grad_right = sample(140, 36);
        assert!(
            grad_left[2] > 190 && grad_right[1] > 180,
            "grad={grad_left:?} -> {grad_right:?}"
        );

        // Verify live resize & HiDPI scaling + a11y live queue
        backend.resize_for_display(100, 80, 2.0);
        assert_eq!(backend.logical_size(), (100.0, 80.0));
        assert_eq!(backend.dpr(), 2.0);
        backend.begin_frame();
        backend.fill_rect(
            Rect::xywh(0.0, 0.0, 100.0, 80.0),
            Color::rgb_u8(16, 180, 90),
        );
        backend.end_frame();
        let hi_px = backend.readback_offscreen_rgba8().expect("2x readback");
        assert_eq!(hi_px.len(), 200 * 160 * 4);

        backend.enqueue_a11y_announcement(jian_a11y::LivePoliteness::Polite, "Canvas ready");
        let drained = backend.drain_a11y_announcements();
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].message, "Canvas ready");
    }
}

//! GPU device / context loss recovery for [`super::WgpuWebBackend`].
//!
//! Browsers drop GPU state routinely: a GPU process crash or driver reset,
//! a backgrounded tab on mobile, too many live contexts. WebGPU reports it
//! through `GPUDevice.lost` (surfaced by `jian-gpu` as `is_device_lost`),
//! WebGL2 through `webglcontextlost` / `webglcontextrestored` on the canvas.
//! Without recovery the canvas stays blank until the page reloads.
//!
//! Recovery rebuilds the whole `GpuContext` + surface on the same canvas.
//! That is async in the browser, so the rebuilt pair is parked here and
//! installed by the next frame; frames in between are skipped rather than
//! submitted to a dead device.

/// Consecutive failed rebuilds before recovery gives up (the error stays in
/// `last_error`); a later context restore or device-lost event re-arms it.
pub(super) const MAX_RECOVERY_ATTEMPTS: u32 = 3;

/// What the next frame should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FrameGate {
    Render,
    /// Do not touch the GPU this frame (context lost, or a rebuild in flight).
    Skip,
    /// Drop the dead surface and start rebuilding the context.
    StartRecovery,
}

/// Transport-free recovery state machine.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct RecoveryFlags {
    /// WebGL2 context is lost and the browser has not restored it yet.
    pub context_lost: bool,
    /// A loss was observed and a rebuild has not started.
    pub needs_recovery: bool,
    /// A rebuild is running.
    pub in_flight: bool,
    /// Consecutive failed rebuilds.
    pub failed_attempts: u32,
}

impl RecoveryFlags {
    pub fn gate(&self, device_lost: bool) -> FrameGate {
        if self.in_flight || self.context_lost {
            return FrameGate::Skip;
        }
        let wants = self.needs_recovery || device_lost;
        if wants && self.failed_attempts < MAX_RECOVERY_ATTEMPTS {
            FrameGate::StartRecovery
        } else if wants {
            FrameGate::Skip
        } else {
            FrameGate::Render
        }
    }

    pub fn on_context_lost(&mut self) {
        self.context_lost = true;
        self.needs_recovery = true;
        // A fresh loss event deserves a fresh retry budget.
        self.failed_attempts = 0;
    }

    pub fn on_context_restored(&mut self) {
        self.context_lost = false;
        self.needs_recovery = true;
    }

    /// A present failed in a way only a rebuild can fix.
    pub fn on_frame_lost(&mut self) {
        self.needs_recovery = true;
    }

    pub fn on_recovery_started(&mut self) {
        self.in_flight = true;
        self.needs_recovery = false;
    }

    pub fn on_recovery_finished(&mut self, ok: bool) {
        self.in_flight = false;
        if ok {
            self.failed_attempts = 0;
        } else {
            self.failed_attempts = self.failed_attempts.saturating_add(1);
            self.needs_recovery = true;
        }
    }
}

/// Whether a present error means the device or surface is gone for good.
pub(super) fn is_loss_error(err: &super::WgpuWebError) -> bool {
    matches!(
        err,
        super::WgpuWebError::Gpu(
            jian_gpu::GpuError::SurfaceLost | jian_gpu::GpuError::DeviceLost { .. }
        )
    )
}

#[cfg(target_arch = "wasm32")]
pub(super) use web::WebRecovery;

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::rc::Rc;

    use jian_gpu::{GpuContext, PhysicalSize, SurfaceSlot};
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;

    use super::super::{surface, WgpuWebError};
    use super::{FrameGate, RecoveryFlags};

    type Rebuilt = Result<(GpuContext, SurfaceSlot), WgpuWebError>;

    #[derive(Default)]
    struct Shared {
        flags: RecoveryFlags,
        ready: Option<Rebuilt>,
        repaint: Option<Rc<dyn Fn()>>,
    }

    fn request_repaint(shared: &Rc<RefCell<Shared>>) {
        let hook = shared.borrow().repaint.clone();
        if let Some(hook) = hook {
            hook();
        }
    }

    /// Canvas loss listeners + the async rebuild slot.
    pub(in crate::wgpu_backend) struct WebRecovery {
        canvas: web_sys::HtmlCanvasElement,
        shared: Rc<RefCell<Shared>>,
        _lost: Closure<dyn FnMut(web_sys::Event)>,
        _restored: Closure<dyn FnMut(web_sys::Event)>,
    }

    impl WebRecovery {
        pub fn install(canvas: &web_sys::HtmlCanvasElement) -> Self {
            let shared = Rc::new(RefCell::new(Shared::default()));

            let on_lost = Rc::clone(&shared);
            let lost = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
                // Without preventDefault the browser never restores the context.
                e.prevent_default();
                on_lost.borrow_mut().flags.on_context_lost();
            });
            let on_restored = Rc::clone(&shared);
            let restored = Closure::<dyn FnMut(web_sys::Event)>::new(move |_e: web_sys::Event| {
                on_restored.borrow_mut().flags.on_context_restored();
                request_repaint(&on_restored);
            });
            let _ = canvas.add_event_listener_with_callback(
                "webglcontextlost",
                lost.as_ref().unchecked_ref(),
            );
            let _ = canvas.add_event_listener_with_callback(
                "webglcontextrestored",
                restored.as_ref().unchecked_ref(),
            );
            Self {
                canvas: canvas.clone(),
                shared,
                _lost: lost,
                _restored: restored,
            }
        }

        pub fn set_repaint_hook(&self, hook: Rc<dyn Fn()>) {
            self.shared.borrow_mut().repaint = Some(hook);
        }

        pub fn take_ready(&self) -> Option<Rebuilt> {
            self.shared.borrow_mut().ready.take()
        }

        pub fn finish(&self, ok: bool) {
            self.shared.borrow_mut().flags.on_recovery_finished(ok);
        }

        pub fn gate(&self, device_lost: bool) -> FrameGate {
            self.shared.borrow().flags.gate(device_lost)
        }

        pub fn on_frame_lost(&self) {
            self.shared.borrow_mut().flags.on_frame_lost();
        }

        /// Rebuild the context + surface on the same canvas; the result is
        /// installed by the next frame, which this requests once ready.
        pub fn start(&self, physical: PhysicalSize, dpr: f32) {
            self.shared.borrow_mut().flags.on_recovery_started();
            let canvas = self.canvas.clone();
            let shared = Rc::clone(&self.shared);
            wasm_bindgen_futures::spawn_local(async move {
                let rebuilt = surface::init_context_and_canvas(&canvas, physical, dpr).await;
                shared.borrow_mut().ready = Some(rebuilt);
                request_repaint(&shared);
            });
        }
    }

    impl Drop for WebRecovery {
        fn drop(&mut self) {
            let _ = self.canvas.remove_event_listener_with_callback(
                "webglcontextlost",
                self._lost.as_ref().unchecked_ref(),
            );
            let _ = self.canvas.remove_event_listener_with_callback(
                "webglcontextrestored",
                self._restored.as_ref().unchecked_ref(),
            );
        }
    }
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;

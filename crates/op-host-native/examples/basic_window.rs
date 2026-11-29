//! Minimal winit + `DesktopRenderer` (`wgpu`) demo that paints chrome
//! (rect / text / box outline) on every frame.
//!
//! Run with:
//! ```text
//! cargo run -p op-host-native --features desktop-host --example basic_window
//! ```

#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use jian_core::scene::Color as JianColor;
use op_editor_ui::{Color, Point2D, Rect, RenderBackend, TextLayout};
use op_host_native::{DesktopRenderer, DesktopSurface, DesktopSurfaceError, RendererSelection};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

fn paint_chrome(renderer: &mut DesktopRenderer, width: f32, height: f32) {
    let rect_fill = Rect {
        origin: Point2D::new(50.0, 50.0),
        size: Point2D::new(100.0, 100.0),
    };
    let rect_outline = Rect {
        origin: Point2D::new(200.0, 50.0),
        size: Point2D::new(200.0, 150.0),
    };
    let text = TextLayout::single_run(
        "Hello 你好",
        "",
        24.0,
        JianColor::rgb(0, 0, 0),
        Point2D::new(50.0, 200.0),
    );

    let mut paint_cb = |backend: &mut dyn RenderBackend| {
        backend.fill_rect(Rect::xywh(0.0, 0.0, width, height), Color::WHITE);
        backend.fill_rect(rect_fill, Color::RED);
        backend.draw_text(&text, Point2D::ZERO);
        backend.stroke_rect(rect_outline, Color::BLUE, 2.0);
    };
    renderer.paint_frame(width, height, &mut paint_cb);
}

struct BasicWindowApp {
    window: Option<Window>,
    renderer: Option<DesktopRenderer>,
    error: Option<DesktopSurfaceError>,
}

impl BasicWindowApp {
    fn new() -> Self {
        Self {
            window: None,
            renderer: None,
            error: None,
        }
    }

    fn paint_current(&mut self) {
        if let (Some(window), Some(renderer)) = (self.window.as_ref(), self.renderer.as_mut()) {
            let size = window.inner_size();
            let dpi = window.scale_factor() as f32;
            paint_chrome(
                renderer,
                size.width as f32 / dpi.max(1.0),
                size.height as f32 / dpi.max(1.0),
            );
        }
    }
}

impl ApplicationHandler for BasicWindowApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("OpenPencil — basic_window (wgpu)")
            .with_inner_size(winit::dpi::LogicalSize::new(800u32, 600u32));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => w,
            Err(err) => {
                eprintln!("basic_window: create_window failed: {err}");
                event_loop.exit();
                return;
            }
        };

        let selection = RendererSelection::from_env();
        match DesktopRenderer::new_for_window(&window, &selection) {
            Ok(renderer) => {
                self.renderer = Some(renderer);
            }
            Err(err) => {
                eprintln!("basic_window: DesktopRenderer::new_for_window failed: {err}");
                self.error = Some(err);
                event_loop.exit();
                return;
            }
        }
        self.window = Some(window);
        self.paint_current();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    if let Err(err) = renderer.resize(size.width, size.height) {
                        eprintln!("basic_window: resize failed: {err}");
                        self.error = Some(err);
                        event_loop.exit();
                    }
                }
                if let Some(window) = self.window.as_ref() {
                    window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.set_dpi(scale_factor as f32);
                }
            }
            WindowEvent::RedrawRequested => {
                self.paint_current();
            }
            _ => {}
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(mut renderer) = self.renderer.take() {
            if let Err(err) = renderer.teardown() {
                eprintln!("basic_window: teardown failed: {err}");
            }
        }
        self.window.take();
    }
}

fn main() {
    let event_loop = match EventLoop::new() {
        Ok(el) => el,
        Err(err) => {
            eprintln!("basic_window: EventLoop::new failed: {err}");
            std::process::exit(1);
        }
    };
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
    let mut app = BasicWindowApp::new();
    if let Err(err) = event_loop.run_app(&mut app) {
        eprintln!("basic_window: run_app exited with error: {err}");
        std::process::exit(1);
    }
    if let Some(err) = app.error {
        eprintln!("basic_window: fatal error during run: {err}");
        std::process::exit(1);
    }
}

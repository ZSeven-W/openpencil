use jian_core::motion::Clip;
use op_editor_ui::layout_scene::LayoutScene;
use op_motion_export::MotionScene;

use crate::{encode_png_rgba8, with_default_wgpu_rasterizer, ExportError, Rgba8Frame};

pub(super) struct FrameRenderer {
    scene: MotionScene,
    transparent: bool,
    reduced_motion: bool,
}

impl FrameRenderer {
    pub(super) fn new(
        scene: &LayoutScene,
        root_id: &str,
        scale: f32,
        clip: Clip,
    ) -> Result<Self, ExportError> {
        Ok(Self {
            scene: MotionScene::new(scene, root_id, scale, clip)?,
            transparent: true,
            reduced_motion: false,
        })
    }

    pub(super) fn with_options(mut self, transparent: bool, reduced_motion: bool) -> Self {
        self.transparent = transparent;
        self.reduced_motion = reduced_motion;
        self
    }

    pub(super) fn size(&self) -> (i32, i32) {
        self.scene.size
    }

    pub(super) fn render(&self, time_ms: u64) -> Result<Rgba8Frame, ExportError> {
        let root = self.scene.sample(time_ms, self.reduced_motion);
        let shader_time = if self.reduced_motion { 0 } else { time_ms };
        with_default_wgpu_rasterizer(|rasterizer| {
            op_editor_ui::shader_clock::with_sample_time(shader_time, || {
                rasterizer.render_nodes_rgba8_with_margin(
                    std::slice::from_ref(&root),
                    self.scene.bounds,
                    self.scene.scale,
                    0.0,
                    self.transparent,
                )
            })
        })
    }

    pub(super) fn render_png(&self, time_ms: u64) -> Result<Vec<u8>, ExportError> {
        let frame = self.render(time_ms)?;
        Ok(encode_png_rgba8(&frame.pixels, frame.width, frame.height)?)
    }

    pub(super) fn read_rgba(&self, time_ms: u64, pixels: &mut [u8]) -> Result<(), ExportError> {
        let frame = self.render(time_ms)?;
        let expected = self.scene.size.0 as usize * self.scene.size.1 as usize * 4;
        if frame.pixels.len() != expected || pixels.len() < expected {
            return Err(ExportError::MotionReadback);
        }
        pixels[..expected].copy_from_slice(&frame.pixels);
        Ok(())
    }
}

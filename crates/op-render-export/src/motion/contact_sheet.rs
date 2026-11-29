use jian_ops_schema::node::PenNode;
use op_editor_ui::{layout_scene::LayoutScene, Rect};

use super::{build_clip, render::FrameRenderer, ClipTrigger};
use crate::{encode_png_rgba8, raster_size, ExportError};

/// One MCP vision result stays within the same surface budget as a still.
pub const MAX_CONTACT_SHEET_FRAMES: u32 = 8;

pub struct MotionContactSheet {
    pub png: Vec<u8>,
    pub frames: Vec<MotionFrameCell>,
}

pub struct MotionFrameCell {
    pub time_ms: u64,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// One PNG containing exact clip samples in input order, at a fixed crop.
pub fn render_motion_contact_sheet(
    scene: &LayoutScene,
    root: &PenNode,
    trigger: &ClipTrigger,
    times_ms: &[u64],
    scale: f32,
) -> Result<MotionContactSheet, ExportError> {
    if times_ms.is_empty() {
        return Err(ExportError::NothingToCapture);
    }
    if times_ms.len() > MAX_CONTACT_SHEET_FRAMES as usize {
        return Err(ExportError::TooManyMotionFrames {
            frames: times_ms.len() as u64,
            limit: MAX_CONTACT_SHEET_FRAMES,
        });
    }
    let clip = build_clip(root, trigger)?;
    let root_id = jian_core::document::tree::node_schema_id(root);
    let renderer = FrameRenderer::new(scene, root_id, scale, clip)?;
    let (width, height) = renderer.size();
    let columns = if times_ms.len() <= 2 {
        times_ms.len()
    } else {
        2
    };
    let rows = times_ms.len().div_ceil(columns);
    let gap = if times_ms.len() > 1 { 8 } else { 0 };
    let sheet_width = width * columns as i32 + gap * (columns as i32 - 1);
    let sheet_height = height * rows as i32 + gap * (rows as i32 - 1);
    let (out_w, out_h) = raster_size(
        Rect::xywh(0.0, 0.0, sheet_width as f32, sheet_height as f32),
        1.0,
        0.0,
    )?;
    let mut sheet = vec![0u8; out_w as usize * out_h as usize * 4];
    let mut frames = Vec::with_capacity(times_ms.len());
    for (index, &time_ms) in times_ms.iter().enumerate() {
        let x = (index % columns) as i32 * (width + gap);
        let y = (index / columns) as i32 * (height + gap);
        let cell = renderer.render(time_ms)?;
        let copy_w = (cell.width as usize).min((out_w - x).max(0) as usize);
        let copy_h = (cell.height as usize).min((out_h - y).max(0) as usize);
        for row in 0..copy_h {
            let src_off = row * cell.width as usize * 4;
            let dst_off = ((y as usize + row) * out_w as usize + x as usize) * 4;
            let row_bytes = copy_w * 4;
            sheet[dst_off..dst_off + row_bytes]
                .copy_from_slice(&cell.pixels[src_off..src_off + row_bytes]);
        }
        frames.push(MotionFrameCell {
            time_ms,
            x,
            y,
            width,
            height,
        });
    }
    let png = encode_png_rgba8(&sheet, out_w as u32, out_h as u32)?;
    Ok(MotionContactSheet { png, frames })
}

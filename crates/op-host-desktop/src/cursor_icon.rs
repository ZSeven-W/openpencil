//! Custom rotate cursor bitmap. Lives in its own module so the
//! main winit event-loop file (`main.rs`) stays under the 800-line
//! cap that all OP modules honor.

use std::f32::consts::PI;

/// Build a 16 × 16 straight-RGBA rotate-cursor bitmap by analytically
/// stroking the Lucide `RotateCw` geometry (24 × 24 viewBox) with round
/// caps/joins and anti-aliased distance fields. Two passes: white halo for
/// legibility on any background, then a near-black core on top.
pub(crate) fn make_rotate_cursor_rgba() -> (Vec<u8>, u16, u16, u16, u16) {
    const SIZE: usize = 16;
    let scale = (SIZE as f32) / 24.0;
    let segments = build_rotate_cw_segments(scale);

    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let halo_radius = 1.2_f32; // stroke width 2.4
    let core_radius = 0.6_f32; // stroke width 1.2

    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let mut min_dist = f32::INFINITY;
            for &((ax, ay), (bx, by)) in &segments {
                let d = point_to_segment_dist(px, py, ax, ay, bx, by);
                if d < min_dist {
                    min_dist = d;
                }
            }

            let halo_a = (halo_radius + 0.5 - min_dist).clamp(0.0, 1.0);
            let core_a = (core_radius + 0.5 - min_dist).clamp(0.0, 1.0);
            if halo_a <= 0.0 && core_a <= 0.0 {
                continue;
            }

            // Porter-Duff source-over: near-black core (0.06) over white halo (1.0).
            let out_a = core_a + halo_a * (1.0 - core_a);
            let rgb = if out_a > 0.0 {
                (0.06 * core_a + 1.0 * halo_a * (1.0 - core_a)) / out_a
            } else {
                0.0
            };
            let c = (rgb.clamp(0.0, 1.0) * 255.0).round() as u8;
            let a = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
            let off = (y * SIZE + x) * 4;
            rgba[off] = c;
            rgba[off + 1] = c;
            rgba[off + 2] = c;
            rgba[off + 3] = a;
        }
    }

    let hotspot = (SIZE as u16) / 2;
    (rgba, SIZE as u16, SIZE as u16, hotspot, hotspot)
}

/// Flatten the Lucide `RotateCw` paths (`M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8`
/// and `M21 3v5h-5`) into scaled line segments.
fn build_rotate_cw_segments(scale: f32) -> Vec<((f32, f32), (f32, f32))> {
    let mut segs = Vec::with_capacity(48);
    // 270-degree circular arc centered at (12, 12), radius 9, from 0 rad (21, 12)
    // clockwise through bottom (12, 21) and left (3, 12) to top (12, 3) at 1.5*PI.
    const ARC_STEPS: usize = 32;
    let cx = 12.0_f32;
    let cy = 12.0_f32;
    let r = 9.0_f32;
    let mut prev = (cx + r, cy);
    for step in 1..=ARC_STEPS {
        let t = (step as f32) / (ARC_STEPS as f32);
        let angle = t * 1.5 * PI;
        let next = (cx + r * angle.cos(), cy + r * angle.sin());
        segs.push((
            (prev.0 * scale, prev.1 * scale),
            (next.0 * scale, next.1 * scale),
        ));
        prev = next;
    }
    // Cubic curve from (12, 3) to (18.74, 5.74) with controls (14.52, 3) and (16.93, 4),
    // followed by line to (21, 8).
    let p0 = (12.0_f32, 3.0_f32);
    let p1 = (14.52_f32, 3.0_f32);
    let p2 = (16.93_f32, 4.0_f32);
    let p3 = (18.74_f32, 5.74_f32);
    const CURVE_STEPS: usize = 8;
    let mut prev_c = p0;
    for step in 1..=CURVE_STEPS {
        let t = (step as f32) / (CURVE_STEPS as f32);
        let u = 1.0 - t;
        let x =
            u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0;
        let y =
            u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1;
        segs.push(((prev_c.0 * scale, prev_c.1 * scale), (x * scale, y * scale)));
        prev_c = (x, y);
    }
    segs.push(((p3.0 * scale, p3.1 * scale), (21.0 * scale, 8.0 * scale)));
    // Arrowhead `M21 3v5h-5`: (21, 3) -> (21, 8) -> (16, 8).
    segs.push(((21.0 * scale, 3.0 * scale), (21.0 * scale, 8.0 * scale)));
    segs.push(((21.0 * scale, 8.0 * scale), (16.0 * scale, 8.0 * scale)));
    segs
}

fn point_to_segment_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    let t = if len_sq <= f32::EPSILON {
        0.0
    } else {
        (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0)
    };
    let cx = ax + abx * t;
    let cy = ay + aby * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

impl crate::DesktopApp {
    #[cfg(target_os = "windows")]
    pub(crate) fn init_pan_cursors(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        let size = (32.0 * self.dpi).round().clamp(32.0, 128.0) as u16;
        let hotspot = (13.0 * f32::from(size) / 32.0).round() as u16;
        let images: [&[u8]; 2] = [
            include_bytes!("../assets/pan-open.png"),
            include_bytes!("../assets/pan-closed.png"),
        ];
        self.pan_cursors = images.map(|bytes| {
            let image = image::load_from_memory(bytes).ok()?;
            let rgba = image.into_rgba8();
            let scaled = image::imageops::resize(
                &rgba,
                size.into(),
                size.into(),
                image::imageops::FilterType::Triangle,
            );
            let source = winit::window::CustomCursor::from_rgba(
                scaled.into_raw(),
                size,
                size,
                hotspot,
                hotspot,
            )
            .ok()?;
            Some(event_loop.create_custom_cursor(source))
        });
    }

    pub(crate) fn pan_cursor(&self, closed: bool) -> winit::window::Cursor {
        use winit::window::{Cursor, CursorIcon};
        #[cfg(target_os = "windows")]
        if let Some(cursor) = &self.pan_cursors[usize::from(closed)] {
            return Cursor::Custom(cursor.clone());
        }
        Cursor::Icon(if closed {
            CursorIcon::Grabbing
        } else {
            CursorIcon::Grab
        })
    }
}

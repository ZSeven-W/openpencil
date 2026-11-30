//! Rendered board thumbnails for the left rail's slides tab and deck strip.
//!
//! Pure-Rust Wave 4 implementation backed by `jian_render::OffscreenRenderer`
//! and PNG encoding via `crate::encode_rgba8_to_png`. Preserves the exact
//! `(board_id, document_revision)` caching, `DEBOUNCE_MS = 180`, and
//! `RENDERS_PER_FRAME = 2` budget without any Skia dependency.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};

use jian_render::{OffscreenConfig, OffscreenRenderer};
use op_editor_ui::layout_scene::SceneNode;
use op_editor_ui::widgets::{canvas_viewport_paint, PaintCx};
use op_editor_ui::{Point2D, Rect, RenderBackend};

#[derive(Default)]
struct SharedThumbOffscreen {
    renderer: Option<OffscreenRenderer>,
    init_failed: bool,
}

static SHARED_THUMB_OFFSCREEN: OnceLock<Mutex<SharedThumbOffscreen>> = OnceLock::new();

/// Maximum thumbnails rendered per frame so the UI thread stays responsive.
pub(in crate::widget_host) const RENDERS_PER_FRAME: usize = 2;

/// Minimum document-idle window (ms) before stale thumbnails re-render.
pub(in crate::widget_host) const DEBOUNCE_MS: u64 = 180;

/// One board's cached PNG thumbnail raster.
pub(in crate::widget_host) struct SlideThumb {
    revision: u64,
    size: Point2D,
    pub(in crate::widget_host) image_id: u64,
    pub(in crate::widget_host) png: Vec<u8>,
}

/// Thumbnail cache for the slides tab and workspace deck strip.
#[derive(Default)]
pub(in crate::widget_host) struct SlideThumbCache {
    entries: HashMap<String, SlideThumb>,
    last_revision: u64,
    revision_changed_ms: u64,
    wake_ms: Option<u64>,
    pub(in crate::widget_host) renders: u64,
}

impl SlideThumbCache {
    /// Record the current document revision and return whether debounce elapsed.
    pub(in crate::widget_host) fn tick(&mut self, revision: u64, now_ms: u64) -> bool {
        if revision != self.last_revision {
            self.last_revision = revision;
            self.revision_changed_ms = now_ms;
            self.wake_ms = Some(now_ms.saturating_add(DEBOUNCE_MS));
            return false;
        }
        if now_ms.saturating_sub(self.revision_changed_ms) >= DEBOUNCE_MS {
            return true;
        }
        self.wake_ms = Some(self.revision_changed_ms.saturating_add(DEBOUNCE_MS));
        false
    }

    pub(in crate::widget_host) fn wake_in(&mut self, now_ms: u64, delay_ms: u64) {
        self.wake_ms = Some(now_ms.saturating_add(delay_ms));
    }

    pub(in crate::widget_host) fn settle(&mut self) {
        self.wake_ms = None;
    }

    pub(in crate::widget_host) fn wake_deadline_ms(&self) -> Option<u64> {
        self.wake_ms
    }

    pub(in crate::widget_host) fn thumb(&self, board_id: &str) -> Option<&SlideThumb> {
        self.entries.get(board_id)
    }

    fn needs_render(&self, board_id: &str, revision: u64, size: Point2D) -> bool {
        match self.entries.get(board_id) {
            None => true,
            Some(entry) => {
                entry.revision != revision
                    || (entry.size.x - size.x).abs() > 0.5
                    || (entry.size.y - size.y).abs() > 0.5
            }
        }
    }

    pub(in crate::widget_host) fn retain_boards(&mut self, live: &[String]) {
        if self.entries.len() <= live.len() {
            return;
        }
        self.entries.retain(|id, _| live.iter().any(|l| l == id));
    }

    /// Render up to [`RENDERS_PER_FRAME`] of the requested boards via `wgpu`.
    pub(in crate::widget_host) fn render_pending(
        &mut self,
        frame: &mut dyn RenderBackend,
        wanted: &[(String, &SceneNode, Point2D)],
        revision: u64,
    ) -> bool {
        let dpi = frame.dpi_scale().clamp(1.0, 2.0);
        let mut rendered = 0usize;
        for (board_id, node, size) in wanted {
            if rendered >= RENDERS_PER_FRAME {
                break;
            }
            if !self.needs_render(board_id, revision, *size) {
                continue;
            }
            let Some(png) = self.render_board(node, *size, dpi) else {
                continue;
            };
            let image_id = thumb_image_id(board_id, revision, *size);
            self.entries.insert(
                board_id.clone(),
                SlideThumb {
                    revision,
                    size: *size,
                    image_id,
                    png,
                },
            );
            self.renders += 1;
            rendered += 1;
        }
        rendered > 0
    }

    pub(in crate::widget_host) fn has_pending(
        &self,
        _frame: &mut dyn RenderBackend,
        wanted: &[(String, &SceneNode, Point2D)],
        revision: u64,
    ) -> bool {
        wanted
            .iter()
            .any(|(id, _, size)| self.needs_render(id, revision, *size))
    }

    fn render_board(&mut self, node: &SceneNode, size: Point2D, dpi: f32) -> Option<Vec<u8>> {
        let bounds = node.aggregate_bounds();
        if bounds.size.x <= 0.0 || bounds.size.y <= 0.0 || size.x <= 0.0 || size.y <= 0.0 {
            return None;
        }
        let lock =
            SHARED_THUMB_OFFSCREEN.get_or_init(|| Mutex::new(SharedThumbOffscreen::default()));
        let mut shared = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if shared.renderer.is_none() && !shared.init_failed {
            match OffscreenRenderer::new_headless() {
                Ok(renderer) => shared.renderer = Some(renderer),
                Err(_) => shared.init_failed = true,
            }
        }
        let renderer = shared.renderer.as_mut()?;
        let lw = size.x.ceil().max(1.0) as u32;
        let lh = size.y.ceil().max(1.0) as u32;
        let zoom = (size.x / bounds.size.x).min(size.y / bounds.size.y);
        let origin = Point2D::new(
            -bounds.origin.x * zoom + (size.x - bounds.size.x * zoom) / 2.0,
            -bounds.origin.y * zoom + (size.y - bounds.size.y * zoom) / 2.0,
        );
        let cfg = OffscreenConfig::new(lw, lh).with_dpr(dpi);
        let frame = renderer
            .render_painter(&cfg, |adapter| {
                adapter.set_baseline_text_origin(true);
                let mut cx = PaintCx { backend: adapter };
                canvas_viewport_paint::paint_node(
                    &mut cx,
                    node,
                    origin,
                    zoom,
                    Rect::xywh(0.0, 0.0, size.x, size.y),
                );
            })
            .ok()?;
        drop(shared);
        crate::encode_rgba8_to_png(&frame.rgba8, frame.width, frame.height)
    }
}

fn thumb_image_id(board_id: &str, revision: u64, size: Point2D) -> u64 {
    let mut h = DefaultHasher::new();
    0x534c_4944_4554u64.hash(&mut h);
    board_id.hash(&mut h);
    revision.hash(&mut h);
    size.x.to_bits().hash(&mut h);
    size.y.to_bits().hash(&mut h);
    h.finish()
}

#[cfg(test)]
#[path = "slides_panel_thumbs_tests.rs"]
mod tests;

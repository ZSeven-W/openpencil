//! Measure-only [`RenderBackend`] facade for text-edit geometry helpers
//! (`text_edit_layout`, `caret_position`, `offset_at_point`).
//!
//! Backed by `jian_render::JianTextEngine` (pure-Rust `parley` + `fontique`,
//! zero Skia).

use op_editor_ui::{Color, Point2D, Rect, RenderBackend, TextLayout};

#[cfg(feature = "wgpu-backend")]
use jian_render::JianTextEngine;

#[cfg(feature = "wgpu-backend")]
pub(crate) struct MeasureOnly<'a> {
    pub inner: &'a JianTextEngine,
}

#[cfg(not(feature = "wgpu-backend"))]
pub(crate) struct MeasureOnly<'a> {
    pub _marker: std::marker::PhantomData<&'a ()>,
}

impl RenderBackend for MeasureOnly<'_> {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {}
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {}
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn save(&mut self) {}
    fn restore(&mut self) {}
    fn translate(&mut self, _: Point2D) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }

    fn measure_text(&mut self, text: &str, font_size: f32) -> f32 {
        self.measure_text_weighted(text, font_size, 400)
    }

    fn measure_text_weighted(&mut self, text: &str, font_size: f32, weight: u16) -> f32 {
        #[cfg(feature = "wgpu-backend")]
        {
            self.inner
                .measure_text_family_styled(text, font_size, "", weight, false)
        }
        #[cfg(not(feature = "wgpu-backend"))]
        {
            let _ = weight;
            text.chars().count() as f32 * font_size * 0.6
        }
    }

    fn measure_text_family(&mut self, text: &str, font_size: f32, family: &str) -> f32 {
        #[cfg(feature = "wgpu-backend")]
        {
            self.inner
                .measure_text_family_styled(text, font_size, family, 400, false)
        }
        #[cfg(not(feature = "wgpu-backend"))]
        {
            let _ = family;
            text.chars().count() as f32 * font_size * 0.6
        }
    }

    fn text_ascent(&mut self, font_size: f32, weight: u16) -> f32 {
        #[cfg(feature = "wgpu-backend")]
        {
            self.inner.text_ascent_family(font_size, "", weight)
        }
        #[cfg(not(feature = "wgpu-backend"))]
        {
            let _ = weight;
            font_size * 0.8
        }
    }

    fn text_ascent_family(&mut self, font_size: f32, family: &str, weight: u16) -> f32 {
        #[cfg(feature = "wgpu-backend")]
        {
            self.inner.text_ascent_family(font_size, family, weight)
        }
        #[cfg(not(feature = "wgpu-backend"))]
        {
            let _ = (family, weight);
            font_size * 0.8
        }
    }
}

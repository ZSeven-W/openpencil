//! Shared no-op drawing surface for [`crate::RenderBackend`] impls that only
//! measure or collect geometry (hit walks, text-edit layout helpers).

/// Expands, inside an `impl RenderBackend for T` block, to every required
/// drawing method as a no-op. The impl still supplies `dpi_scale` and any
/// measurement overrides it needs.
#[macro_export]
macro_rules! discard_render_backend_draws {
    () => {
        fn begin_frame(&mut self) {}
        fn end_frame(&mut self) {}
        fn fill_rect(&mut self, _: $crate::Rect, _: $crate::Color) {}
        fn stroke_rect(&mut self, _: $crate::Rect, _: $crate::Color, _: f32) {}
        fn draw_text(&mut self, _: &$crate::TextLayout, _: $crate::Point2D) {}
        fn clip_rect(&mut self, _: $crate::Rect) {}
        fn stroke_line(
            &mut self,
            _: $crate::Point2D,
            _: $crate::Point2D,
            _: $crate::Color,
            _: f32,
        ) {
        }
        fn fill_round_rect(&mut self, _: $crate::Rect, _: f32, _: $crate::Color) {}
        fn stroke_round_rect(&mut self, _: $crate::Rect, _: f32, _: $crate::Color, _: f32) {}
        fn stroke_svg_path(
            &mut self,
            _: &str,
            _: $crate::Point2D,
            _: f32,
            _: $crate::Color,
            _: f32,
        ) {
        }
        fn save(&mut self) {}
        fn restore(&mut self) {}
        fn translate(&mut self, _: $crate::Point2D) {}
        fn resize(&mut self, _: u32, _: u32) {}
    };
}

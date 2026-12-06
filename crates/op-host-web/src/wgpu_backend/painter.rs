//! `op_editor_ui::RenderBackend` delegation for
//! [`super::WgpuWebBackend`], forwarding all vector, SDF, gradient, shadow,
//! image, clip, layer, and `jian-text` measurement calls to `PainterSceneAdapter`.

use jian_widgets::TextMetrics;
use op_editor_ui::{
    Color, ImageAdjustments, ImageBlendMode, ImageDrawMode, Point2D, Rect, RenderBackend,
    TextBaselineRequest, TextLayout,
};

use super::browser_text::{first_baseline, BrowserMetrics, BrowserTextStyle};
use super::WgpuWebBackend;

impl WgpuWebBackend {
    /// Browser metrics for `text` when the registered fonts cannot cover it,
    /// `None` when `jian-text` can shape it. Paint (`draw_text`) and every
    /// measurement below take the same branch for the same text.
    fn browser_metrics(
        &mut self,
        text: &str,
        family: &str,
        font_size: f32,
        weight: u16,
        italic: bool,
    ) -> Option<BrowserMetrics> {
        if self.text_engine.covers_text(text) {
            return None;
        }
        Some(self.browser_text.measure(&BrowserTextStyle {
            text,
            family,
            font_size,
            weight,
            italic,
        }))
    }
}

impl RenderBackend for WgpuWebBackend {
    fn begin_frame(&mut self) {
        self.painter.set_clear_color(self.clear_color);
        self.painter.begin_frame();
        if (self.dpr - 1.0).abs() > f32::EPSILON {
            self.painter.save();
            self.painter
                .scale(Point2D::new(self.dpr, self.dpr), Point2D::ZERO);
        }
    }

    fn end_frame(&mut self) {
        self.painter.end_frame();
        self.present_frame();
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.painter.fill_rect(rect, color);
    }

    fn stroke_rect(&mut self, rect: Rect, color: Color, width: f32) {
        self.painter.stroke_rect(rect, color, width);
    }

    fn draw_text(&mut self, layout: &TextLayout, origin: Point2D) {
        if layout
            .runs()
            .iter()
            .all(|run| self.text_engine.covers_text(&run.content))
        {
            self.painter.draw_text(layout, origin);
            return;
        }
        let baseline_origin = self.painter.text_origin_is_baseline();
        for run in layout.runs() {
            if self.text_engine.covers_text(&run.content) {
                let single = TextLayout::from_runs(vec![run.clone()], layout.italic());
                self.painter.draw_text(&single, origin);
                continue;
            }
            let run_origin = [origin.x + run.origin.x, origin.y + run.origin.y];
            let sprites = self.browser_text.sprites_for_layout_run(
                run,
                layout.italic(),
                run_origin,
                baseline_origin,
                self.dpr,
            );
            for sprite in sprites {
                self.painter.push_sprite(sprite);
            }
        }
    }

    fn text_origin_is_baseline(&self) -> bool {
        self.painter.text_origin_is_baseline()
    }

    fn clip_rect(&mut self, rect: Rect) {
        self.painter.clip_rect(rect);
    }

    fn clip_round_rect(&mut self, rect: Rect, radius: f32) {
        self.painter.clip_round_rect(rect, radius);
    }

    fn clip_round_rect_per_corner(&mut self, rect: Rect, radii: [f32; 4]) {
        self.painter.clip_round_rect_per_corner(rect, radii);
    }

    fn clip_oval(&mut self, bounds: Rect) {
        self.painter.clip_oval(bounds);
    }

    fn clip_polygon(&mut self, points: &[Point2D]) {
        self.painter.clip_polygon(points);
    }

    fn clip_svg_path_in_rect(&mut self, d: &str, rect: Rect, even_odd: bool) {
        self.painter.clip_svg_path_in_rect(d, rect, even_odd);
    }

    fn stroke_line(&mut self, from: Point2D, to: Point2D, color: Color, width: f32) {
        self.painter.stroke_line(from, to, color, width);
    }

    fn fill_round_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        self.painter.fill_round_rect(rect, radius, color);
    }

    fn stroke_round_rect(&mut self, rect: Rect, radius: f32, color: Color, width: f32) {
        self.painter.stroke_round_rect(rect, radius, color, width);
    }

    fn fill_round_rect_per_corner(&mut self, rect: Rect, radii: [f32; 4], color: Color) {
        self.painter.fill_round_rect_per_corner(rect, radii, color);
    }

    fn stroke_round_rect_per_corner(
        &mut self,
        rect: Rect,
        radii: [f32; 4],
        color: Color,
        width: f32,
    ) {
        self.painter
            .stroke_round_rect_per_corner(rect, radii, color, width);
    }

    fn fill_oval(&mut self, bounds: Rect, color: Color) {
        self.painter.fill_oval(bounds, color);
    }

    fn stroke_oval(&mut self, bounds: Rect, color: Color, width: f32) {
        self.painter.stroke_oval(bounds, color, width);
    }

    fn stroke_svg_path(&mut self, d: &str, top_left: Point2D, size: f32, color: Color, width: f32) {
        self.painter
            .stroke_svg_path(d, top_left, size, color, width);
    }

    fn fill_svg_path(&mut self, d: &str, top_left: Point2D, size: f32, viewbox: f32, color: Color) {
        self.painter
            .fill_svg_path(d, top_left, size, viewbox, color);
    }

    fn fill_svg_path_with_fill_rule(
        &mut self,
        d: &str,
        top_left: Point2D,
        size: f32,
        viewbox: f32,
        color: Color,
        even_odd: bool,
    ) {
        self.painter
            .fill_svg_path_with_fill_rule(d, top_left, size, viewbox, color, even_odd);
    }

    fn fill_svg_path_in_rect(&mut self, d: &str, rect: Rect, color: Color) {
        self.painter.fill_svg_path_in_rect(d, rect, color);
    }

    fn fill_svg_path_in_rect_with_fill_rule(
        &mut self,
        d: &str,
        rect: Rect,
        color: Color,
        even_odd: bool,
    ) {
        self.painter
            .fill_svg_path_in_rect_with_fill_rule(d, rect, color, even_odd);
    }

    fn stroke_svg_path_in_rect(&mut self, d: &str, rect: Rect, color: Color, width: f32) {
        self.painter.stroke_svg_path_in_rect(d, rect, color, width);
    }

    fn fill_svg_path_in_rect_linear_gradient(
        &mut self,
        d: &str,
        rect: Rect,
        stops: &[(f32, Color)],
        angle_deg: f32,
        opacity: f32,
    ) {
        self.painter
            .fill_svg_path_in_rect_linear_gradient(d, rect, stops, angle_deg, opacity);
    }

    fn fill_svg_path_in_rect_linear_gradient_with_fill_rule(
        &mut self,
        d: &str,
        rect: Rect,
        stops: &[(f32, Color)],
        angle_deg: f32,
        opacity: f32,
        even_odd: bool,
    ) {
        self.painter
            .fill_svg_path_in_rect_linear_gradient_with_fill_rule(
                d, rect, stops, angle_deg, opacity, even_odd,
            );
    }

    fn fill_inner_shadow_svg_path(
        &mut self,
        d: &str,
        rect: Rect,
        offset_x: f32,
        offset_y: f32,
        blur: f32,
        color: Color,
    ) {
        self.painter
            .fill_inner_shadow_svg_path(d, rect, offset_x, offset_y, blur, color);
    }

    fn fill_inner_shadow_svg_path_with_fill_rule(
        &mut self,
        d: &str,
        rect: Rect,
        offset_x: f32,
        offset_y: f32,
        blur: f32,
        color: Color,
        even_odd: bool,
    ) {
        self.painter.fill_inner_shadow_svg_path_with_fill_rule(
            d, rect, offset_x, offset_y, blur, color, even_odd,
        );
    }

    fn fill_svg_path_in_rect_radial_gradient(
        &mut self,
        d: &str,
        rect: Rect,
        stops: &[(f32, Color)],
        cx_frac: f32,
        cy_frac: f32,
        radius_frac: f32,
        opacity: f32,
    ) {
        self.painter.fill_svg_path_in_rect_radial_gradient(
            d,
            rect,
            stops,
            cx_frac,
            cy_frac,
            radius_frac,
            opacity,
        );
    }

    fn fill_svg_path_in_rect_radial_gradient_with_fill_rule(
        &mut self,
        d: &str,
        rect: Rect,
        stops: &[(f32, Color)],
        cx_frac: f32,
        cy_frac: f32,
        radius_frac: f32,
        opacity: f32,
        even_odd: bool,
    ) {
        self.painter
            .fill_svg_path_in_rect_radial_gradient_with_fill_rule(
                d,
                rect,
                stops,
                cx_frac,
                cy_frac,
                radius_frac,
                opacity,
                even_odd,
            );
    }

    fn fill_drop_shadow(&mut self, rect: Rect, radius: f32, blur: f32, color: Color) {
        self.painter.fill_drop_shadow(rect, radius, blur, color);
    }

    fn push_blur_layer(&mut self, sigma: f32) {
        self.painter.push_blur_layer(sigma);
    }

    fn push_composite_layer(&mut self, bounds: Rect, opacity: f32, mode: ImageBlendMode) {
        self.painter.push_composite_layer(bounds, opacity, mode);
    }

    fn supports_pixel_masks(&self) -> bool {
        self.painter.supports_pixel_masks()
    }

    fn push_mask_source_layer(&mut self, luminance: bool) {
        self.painter.push_mask_source_layer(luminance);
    }

    fn push_blend_layer(&mut self, mode: ImageBlendMode) {
        self.painter.push_blend_layer(mode);
    }

    fn push_backdrop_blur_layer(&mut self, sigma: f32) {
        self.painter.push_backdrop_blur_layer(sigma);
    }

    fn push_glass_layer(&mut self, sigma: f32, glass: op_editor_ui::GlassRefraction) {
        self.painter.push_glass_layer(sigma, glass);
    }

    fn fill_polygon(&mut self, points: &[Point2D], color: Color) {
        self.painter.fill_polygon(points, color);
    }

    fn draw_image_thumb(&mut self, rect: Rect, image_id: u64, jpeg: &[u8]) {
        self.painter.draw_image_thumb(rect, image_id, jpeg);
    }

    fn draw_image(&mut self, rect: Rect, image_id: u64, encoded: &[u8]) {
        self.painter.draw_image(rect, image_id, encoded);
    }

    fn draw_image_with_mode(
        &mut self,
        rect: Rect,
        image_id: u64,
        encoded: &[u8],
        mode: ImageDrawMode,
    ) {
        self.painter
            .draw_image_with_mode(rect, image_id, encoded, mode);
    }

    fn draw_image_with_options(
        &mut self,
        rect: Rect,
        image_id: u64,
        encoded: &[u8],
        mode: ImageDrawMode,
        adjustments: ImageAdjustments,
        opacity: f32,
        corner_radius: f32,
    ) {
        self.painter.draw_image_with_options(
            rect,
            image_id,
            encoded,
            mode,
            adjustments,
            opacity,
            corner_radius,
        );
    }

    fn draw_image_with_options_and_transform(
        &mut self,
        rect: Rect,
        image_id: u64,
        encoded: &[u8],
        mode: ImageDrawMode,
        adjustments: ImageAdjustments,
        opacity: f32,
        corner_radius: f32,
        transform: Option<[f32; 6]>,
    ) {
        self.painter.draw_image_with_options_and_transform(
            rect,
            image_id,
            encoded,
            mode,
            adjustments,
            opacity,
            corner_radius,
            transform,
        );
    }

    fn draw_image_with_options_transform_and_blend(
        &mut self,
        rect: Rect,
        image_id: u64,
        encoded: &[u8],
        mode: ImageDrawMode,
        adjustments: ImageAdjustments,
        opacity: f32,
        corner_radius: f32,
        transform: Option<[f32; 6]>,
        blend_mode: ImageBlendMode,
    ) {
        self.painter.draw_image_with_options_transform_and_blend(
            rect,
            image_id,
            encoded,
            mode,
            adjustments,
            opacity,
            corner_radius,
            transform,
            blend_mode,
        );
    }

    fn draw_image_with_options_transform_blend_and_tile_scale(
        &mut self,
        rect: Rect,
        image_id: u64,
        encoded: &[u8],
        mode: ImageDrawMode,
        adjustments: ImageAdjustments,
        opacity: f32,
        corner_radius: f32,
        transform: Option<[f32; 6]>,
        blend_mode: ImageBlendMode,
        original_size: Option<[f32; 2]>,
        tile_scale: f32,
    ) {
        self.painter
            .draw_image_with_options_transform_blend_and_tile_scale(
                rect,
                image_id,
                encoded,
                mode,
                adjustments,
                opacity,
                corner_radius,
                transform,
                blend_mode,
                original_size,
                tile_scale,
            );
    }

    fn fill_round_rect_linear_gradient(
        &mut self,
        rect: Rect,
        radius: f32,
        stops: &[(f32, Color)],
        angle_deg: f32,
        opacity: f32,
    ) {
        self.painter
            .fill_round_rect_linear_gradient(rect, radius, stops, angle_deg, opacity);
    }

    fn fill_round_rect_linear_gradient_per_corner(
        &mut self,
        rect: Rect,
        radii: [f32; 4],
        stops: &[(f32, Color)],
        angle_deg: f32,
        opacity: f32,
    ) {
        self.painter
            .fill_round_rect_linear_gradient_per_corner(rect, radii, stops, angle_deg, opacity);
    }

    fn fill_round_rect_radial_gradient(
        &mut self,
        rect: Rect,
        radius: f32,
        stops: &[(f32, Color)],
        cx_frac: f32,
        cy_frac: f32,
        radius_frac: f32,
        opacity: f32,
    ) {
        self.painter.fill_round_rect_radial_gradient(
            rect,
            radius,
            stops,
            cx_frac,
            cy_frac,
            radius_frac,
            opacity,
        );
    }

    fn fill_round_rect_radial_gradient_per_corner(
        &mut self,
        rect: Rect,
        radii: [f32; 4],
        stops: &[(f32, Color)],
        cx_frac: f32,
        cy_frac: f32,
        radius_frac: f32,
        opacity: f32,
    ) {
        self.painter.fill_round_rect_radial_gradient_per_corner(
            rect,
            radii,
            stops,
            cx_frac,
            cy_frac,
            radius_frac,
            opacity,
        );
    }

    fn fill_round_rect_mesh_gradient(
        &mut self,
        rect: Rect,
        radius: f32,
        rows: u32,
        cols: u32,
        colors: &[Color],
        opacity: f32,
    ) {
        self.painter
            .fill_round_rect_mesh_gradient(rect, radius, rows, cols, colors, opacity);
    }

    fn fill_round_rect_mesh_gradient_per_corner(
        &mut self,
        rect: Rect,
        radii: [f32; 4],
        rows: u32,
        cols: u32,
        colors: &[Color],
        opacity: f32,
    ) {
        self.painter
            .fill_round_rect_mesh_gradient_per_corner(rect, radii, rows, cols, colors, opacity);
    }

    fn fill_round_rect_shader(
        &mut self,
        rect: Rect,
        radius: f32,
        sksl: &str,
        uniforms: &[(&str, &[f32])],
        opacity: f32,
        fallback: Color,
    ) {
        self.painter
            .fill_round_rect_shader(rect, radius, sksl, uniforms, opacity, fallback);
    }

    fn fill_round_rect_shader_per_corner(
        &mut self,
        rect: Rect,
        radii: [f32; 4],
        sksl: &str,
        uniforms: &[(&str, &[f32])],
        opacity: f32,
        fallback: Color,
    ) {
        self.painter
            .fill_round_rect_shader_per_corner(rect, radii, sksl, uniforms, opacity, fallback);
    }

    fn save(&mut self) {
        self.painter.save();
    }

    fn restore(&mut self) {
        self.painter.restore();
    }

    fn translate(&mut self, offset: Point2D) {
        self.painter.translate(offset);
    }

    fn scale(&mut self, scale: Point2D, pivot: Point2D) {
        self.painter.scale(scale, pivot);
    }

    fn rotate(&mut self, radians: f32, pivot: Point2D) {
        self.painter.rotate(radians, pivot);
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.resize_for_display(width, height, self.dpr);
    }

    fn dpi_scale(&self) -> f32 {
        self.dpr
    }

    fn measure_text_weighted(&mut self, text: &str, font_size: f32, weight: u16) -> f32 {
        if let Some(m) = self.browser_metrics(text, "", font_size, weight, false) {
            return m.width;
        }
        self.painter.measure_text_weighted(text, font_size, weight)
    }

    fn text_ascent(&mut self, font_size: f32, weight: u16) -> f32 {
        self.painter.text_ascent(font_size, weight)
    }

    fn text_ascent_family(&mut self, font_size: f32, family: &str, weight: u16) -> f32 {
        self.painter.text_ascent_family(font_size, family, weight)
    }

    fn text_first_baseline(&mut self, request: &TextBaselineRequest<'_>) -> f32 {
        if let Some(m) = self.browser_metrics(
            request.text,
            request.font_family,
            request.font_size,
            request.font_weight,
            request.italic,
        ) {
            return first_baseline(&m, request.font_size, request.line_height);
        }
        self.painter.text_first_baseline(request)
    }

    fn measure_text_styled(
        &mut self,
        text: &str,
        font_size: f32,
        weight: u16,
        italic: bool,
    ) -> f32 {
        if let Some(m) = self.browser_metrics(text, "", font_size, weight, italic) {
            return m.width;
        }
        self.painter
            .measure_text_styled(text, font_size, weight, italic)
    }

    fn measure_text_family(&mut self, text: &str, font_size: f32, family: &str) -> f32 {
        if let Some(m) = self.browser_metrics(text, family, font_size, 400, false) {
            return m.width;
        }
        self.painter.measure_text_family(text, font_size, family)
    }

    fn measure_text_family_styled(
        &mut self,
        text: &str,
        font_size: f32,
        family: &str,
        weight: u16,
        italic: bool,
    ) -> f32 {
        if let Some(m) = self.browser_metrics(text, family, font_size, weight, italic) {
            return m.width;
        }
        self.painter
            .measure_text_family_styled(text, font_size, family, weight, italic)
    }

    fn measure_text_metrics_family_styled(
        &mut self,
        text: &str,
        font_size: f32,
        family: &str,
        weight: u16,
        italic: bool,
    ) -> TextMetrics {
        if let Some(m) = self.browser_metrics(text, family, font_size, weight, italic) {
            // Line box = the font box; offsets are measured from its top.
            return TextMetrics {
                width: m.width,
                line_height: m.font_height(),
                baseline: m.ascent,
                ink_top: m.ascent - m.ink_ascent,
                ink_bottom: m.ascent + m.ink_descent,
            };
        }
        self.painter
            .measure_text_metrics_family_styled(text, font_size, family, weight, italic)
    }
}

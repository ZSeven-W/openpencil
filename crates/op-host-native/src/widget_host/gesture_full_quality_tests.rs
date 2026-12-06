//! Canvas gestures paint at full quality: shadows and blurs stay on
//! while a pan is live, so nothing swaps from degraded to sharp when
//! the gesture ends.

use super::WidgetHostNative;
use op_editor_ui::{Color, ImageBlendMode, Point2D, Rect, RenderBackend, TextLayout};

#[derive(Default)]
struct EffectCounter {
    shadows: usize,
    blurs: usize,
    backdrops: usize,
}

impl RenderBackend for EffectCounter {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {}
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {}
    fn save(&mut self) {}
    fn push_composite_layer(&mut self, _: Rect, _: f32, _: ImageBlendMode) {}
    fn restore(&mut self) {}
    fn translate(&mut self, _: Point2D) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {}
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        2.0
    }
    fn fill_drop_shadow(&mut self, _: Rect, _: f32, _: f32, _: Color) {
        self.shadows += 1;
    }
    fn push_blur_layer(&mut self, _: f32) {
        self.blurs += 1;
    }
    fn push_backdrop_blur_layer(&mut self, _: f32) {
        self.backdrops += 1;
    }
}

fn host_with_effect_node() -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    let doc = jian_ops_schema::load_str(
        r##"{"version":"1.0.0","children":[
          {"type":"frame","id":"glass","name":"Glass","x":0,"y":0,
           "width":240,"height":160,"cornerRadius":24,
           "fill":[{"type":"solid","color":"#FFFFFF80"}],
           "effects":[
             {"type":"shadow","offsetX":0,"offsetY":8,"blur":24,"spread":0,"color":"#00000040"},
             {"type":"background_blur","radius":24},
             {"type":"blur","radius":8}
           ]}
        ]}"##,
    )
    .expect("fixture JSON parses")
    .value;
    *host.editor_state_mut() = op_editor_core::EditorState::from_document(doc);
    host.editor_state_mut().viewport.pan_x = 300.0;
    host.editor_state_mut().viewport.pan_y = 200.0;
    host.mark_paint_dirty_for_test();
    host
}

fn paint_counts(host: &mut WidgetHostNative) -> EffectCounter {
    let mut counter = EffectCounter::default();
    host.paint(&mut counter, 1200.0, 800.0);
    counter
}

#[test]
fn pan_gesture_frames_keep_shadows_and_blurs() {
    let mut host = host_with_effect_node();
    host.set_now_ms(1_000);
    let idle = paint_counts(&mut host);
    assert!(idle.shadows > 0 && idle.blurs > 0 && idle.backdrops > 0);

    assert!(host.apply_pan_gesture(600.0, 400.0, 12.0, 0.0, 1200.0, 800.0));
    assert!(host.fast_interaction_active(), "the pan must be live");
    let live = paint_counts(&mut host);
    assert_eq!(live.shadows, idle.shadows, "drop shadows vanished mid-pan");
    assert_eq!(live.blurs, idle.blurs, "layer blur vanished mid-pan");
    assert_eq!(
        live.backdrops, idle.backdrops,
        "backdrop blur vanished mid-pan"
    );
    assert_eq!(
        host.next_animation_deadline_ms(),
        None,
        "a full-quality pan frame needs no gesture-end repaint"
    );
}

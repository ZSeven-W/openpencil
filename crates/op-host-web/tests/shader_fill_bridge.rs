//! Regression coverage for pure-Rust `WgpuWebBackend` shader fills (`turbulence`,
//! WGSL / legacy SkSL compat, translation invariance, and safety-guard fallback).

#[test]
fn wgpu_backend_overrides_both_shader_fill_methods() {
    let painter = std::fs::read_to_string(format!(
        "{}/src/wgpu_backend/painter.rs",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("wgpu painter source is readable");

    for method in [
        "fn fill_round_rect_shader(",
        "fn fill_round_rect_shader_per_corner(",
    ] {
        assert!(
            painter.contains(method),
            "WgpuWebBackend must override `{method}` instead of falling back to solid fill"
        );
    }
}

#[cfg(all(feature = "web", feature = "wgpu-backend", not(target_arch = "wasm32")))]
mod wgpu_shader_readback_tests {
    use op_editor_ui::{Color, Rect, RenderBackend};
    use op_host_web::wgpu_backend::WgpuWebBackend;

    fn turbulence_scene_shader() -> op_editor_ui::layout_scene::SceneShader {
        let fixture = r#"{
          "version":"1.0.0","pages":[{"id":"p","name":"P","children":[{
            "type":"rectangle","id":"r","width":64,"height":64,
            "fill":[{"type":"shader","preset":"turbulence",
              "sksl":"AUTHOR_SOURCE_MUST_LOSE",
              "uniforms":{"baseFrequency":[0.08,0.11],"seed":7,"numOctaves":3}}]
          }]}],"children":[]
        }"#;
        let document = jian_ops_schema::load_str(fixture)
            .expect("preset fixture parses")
            .value;
        let scene = op_pen_loader::pen_document_to_layout_scene(
            &document,
            &std::collections::BTreeMap::new(),
            0,
        );
        scene.pages[0].children[0]
            .shader
            .clone()
            .expect("loader expands turbulence")
    }

    fn channel_variance(values: impl Iterator<Item = u8>) -> f64 {
        let values: Vec<f64> = values.map(f64::from).collect();
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        values
            .iter()
            .map(|value| (value - mean).powi(2))
            .sum::<f64>()
            / values.len() as f64
    }

    fn render_shader_crop(
        backend: &mut WgpuWebBackend,
        shader: &op_editor_ui::layout_scene::SceneShader,
        x: u32,
        y: u32,
    ) -> Vec<u8> {
        let uniforms: Vec<(&str, &[f32])> = shader
            .uniforms
            .iter()
            .map(|u| (u.name.as_str(), u.values.as_slice()))
            .collect();
        backend.begin_frame();
        backend.fill_rect(Rect::xywh(0.0, 0.0, 160.0, 160.0), Color::TRANSPARENT);
        backend.fill_round_rect_shader(
            Rect::xywh(x as f32, y as f32, 64.0, 64.0),
            0.0,
            &shader.sksl,
            &uniforms,
            1.0,
            Color::GREEN,
        );
        backend.end_frame();
        assert!(
            backend.last_error().is_none(),
            "err={:?}",
            backend.last_error()
        );
        let full = backend.readback_offscreen_rgba8().expect("readback");
        let mut crop = Vec::with_capacity(64 * 64 * 4);
        for row in 0..64 {
            let start = (((y + row) * 160 + x) * 4) as usize;
            crop.extend_from_slice(&full[start..start + 64 * 4]);
        }
        crop
    }

    #[test]
    fn turbulence_preset_renders_non_flat_noise_and_is_translation_invariant_on_wgpu() {
        let shader = turbulence_scene_shader();
        assert!(!shader.sksl.contains("AUTHOR_SOURCE_MUST_LOSE"));

        let mut backend = WgpuWebBackend::new_headless(1.0, 160, 160).expect("headless wgpu");
        let first = render_shader_crop(&mut backend, &shader, 5, 7);
        let second = render_shader_crop(&mut backend, &shader, 80, 80);

        let variance = channel_variance(first.chunks_exact(4).map(|p| p[0]));
        assert!(
            variance > 50.0,
            "turbulence preset on wgpu must produce non-flat noise, got variance={variance}"
        );
        // Compare the 62x62 interior (excluding the 1px SDF AA border where
        // odd vs even 2x2 hardware derivative quads sample `fwidth(d)` slightly
        // differently) to prove rect-local noise coordinates never swim.
        let mut max_interior_diff = 0u8;
        for row in 1..63usize {
            for col in 1..63usize {
                let off = (row * 64 + col) * 4;
                for ch in 0..4 {
                    max_interior_diff =
                        max_interior_diff.max(first[off + ch].abs_diff(second[off + ch]));
                }
            }
        }
        assert!(
            max_interior_diff <= 1,
            "wgpu turbulence interior must stay rect-local and not swim under translation (max_interior_diff={max_interior_diff})"
        );
    }

    #[test]
    fn malicious_unbounded_loop_shader_falls_back_gracefully_to_solid_color() {
        let mut backend = WgpuWebBackend::new_headless(1.0, 64, 64).expect("headless wgpu");
        let infinite_wgsl = r#"
@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    var x: f32 = uv.x;
    loop {
        x = x + 0.001;
    }
    return vec4<f32>(x, 0.0, 0.0, 1.0);
}
"#;
        backend.begin_frame();
        backend.fill_rect(Rect::xywh(0.0, 0.0, 64.0, 64.0), Color::rgb_u8(0, 0, 0));
        backend.fill_round_rect_shader_per_corner(
            Rect::xywh(8.0, 8.0, 48.0, 48.0),
            [4.0; 4],
            infinite_wgsl,
            &[],
            1.0,
            Color::rgb_u8(220, 40, 60),
        );
        backend.end_frame();

        assert!(
            backend.last_error().is_none(),
            "err={:?}",
            backend.last_error()
        );
        let px = backend.readback_offscreen_rgba8().expect("readback");
        let i = ((32 * 64 + 32) * 4) as usize;
        assert!(
            px[i] > 200 && px[i + 1] < 60,
            "rejected shader must fall back to red solid color, got {:?}",
            &px[i..i + 4]
        );
    }
}

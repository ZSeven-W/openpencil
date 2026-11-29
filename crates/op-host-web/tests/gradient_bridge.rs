//! Pure-Rust `WgpuWebBackend` linear, radial, per-corner, and mesh gradient tests.

#[cfg(all(feature = "wgpu-backend", not(target_arch = "wasm32")))]
#[test]
fn wgpu_backend_renders_linear_radial_and_mesh_gradients_with_readback() {
    use op_editor_ui::{Color, Rect, RenderBackend};
    use op_host_web::wgpu_backend::WgpuWebBackend;

    let mut backend = WgpuWebBackend::new_headless(1.0, 240, 120).expect("headless wgpu");
    backend.begin_frame();
    backend.fill_rect(
        Rect::xywh(0.0, 0.0, 240.0, 120.0),
        Color::rgb_u8(12, 14, 18),
    );

    // Left: horizontal linear gradient (red -> blue)
    backend.fill_round_rect_linear_gradient_per_corner(
        Rect::xywh(10.0, 10.0, 64.0, 96.0),
        [10.0, 4.0, 10.0, 4.0],
        &[
            (0.0, Color::rgb_u8(240, 30, 30)),
            (1.0, Color::rgb_u8(30, 60, 240)),
        ],
        0.0,
        1.0,
    );

    // Center: radial gradient (green center -> yellow edge)
    backend.fill_round_rect_radial_gradient_per_corner(
        Rect::xywh(88.0, 10.0, 64.0, 96.0),
        [8.0, 8.0, 8.0, 8.0],
        &[
            (0.0, Color::rgb_u8(20, 220, 80)),
            (1.0, Color::rgb_u8(240, 210, 20)),
        ],
        0.5,
        0.5,
        0.5,
        1.0,
    );

    // Right: 2x2 Gouraud mesh gradient (red TL, green TR, blue BL, white BR)
    backend.fill_round_rect_mesh_gradient_per_corner(
        Rect::xywh(166.0, 10.0, 64.0, 96.0),
        [6.0, 12.0, 6.0, 12.0],
        2,
        2,
        &[
            Color::rgb_u8(240, 30, 30),
            Color::rgb_u8(30, 230, 40),
            Color::rgb_u8(30, 60, 240),
            Color::rgb_u8(245, 245, 245),
        ],
        1.0,
    );
    backend.end_frame();

    assert!(
        backend.last_error().is_none(),
        "err={:?}",
        backend.last_error()
    );
    let rgba = backend.readback_offscreen_rgba8().expect("rgba8 readback");
    let px = |x: u32, y: u32| {
        let i = ((y * 240 + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };

    // Linear gradient shifts from red on the left to blue on the right.
    let lin_l = px(16, 58);
    let lin_r = px(68, 58);
    assert!(lin_l[0] > 180 && lin_l[2] < 100, "lin_l={lin_l:?}");
    assert!(lin_r[2] > 180 && lin_r[0] < 100, "lin_r={lin_r:?}");

    // Radial gradient is green at center and warm yellow near the outer radius (max(64,96)*0.5=48px).
    let rad_c = px(120, 58);
    let rad_e = px(146, 98);
    assert!(rad_c[1] > 180 && rad_c[0] < 100, "rad_c={rad_c:?}");
    assert!(rad_e[0] > 170 && rad_e[1] > 170, "rad_e={rad_e:?}");

    // Mesh gradient corners reflect TL red and BR bright white.
    let mesh_tl = px(174, 22);
    let mesh_br = px(222, 94);
    assert!(mesh_tl[0] > 150 && mesh_tl[2] < 100, "mesh_tl={mesh_tl:?}");
    assert!(
        mesh_br[0] > 150 && mesh_br[1] > 150 && mesh_br[2] > 150,
        "mesh_br={mesh_br:?}"
    );
}

#[test]
fn wgpu_painter_overrides_all_gradient_methods() {
    let painter = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/wgpu_backend/painter.rs"
    ))
    .expect("wgpu painter source is readable");

    for method in [
        "fn fill_round_rect_linear_gradient(",
        "fn fill_round_rect_linear_gradient_per_corner(",
        "fn fill_round_rect_radial_gradient(",
        "fn fill_round_rect_radial_gradient_per_corner(",
        "fn fill_round_rect_mesh_gradient(",
        "fn fill_round_rect_mesh_gradient_per_corner(",
    ] {
        assert!(
            painter.contains(method),
            "WgpuWebBackend RenderBackend impl must override `{method}`"
        );
    }
}

//! Frame-time probe for large documents (issue #309).
//!
//! Ignored by default: point `OP_PERF_DOC` at a `.op` file and run
//! `cargo test --release -p op-host-native --test large_doc_frame_probe -- --ignored --nocapture`.
//! It fits the document into a HiDPI viewport, then times still frames and
//! wheel-pan frames through the real headless `wgpu` renderer.

#![cfg(feature = "desktop-host")]

use std::time::{Duration, Instant};

use op_editor_core::EditorState;
use op_host_native::{WgpuDesktopRenderer, WidgetHostNative};

const WIDTH: f32 = 1600.0;
const HEIGHT: f32 = 900.0;
const DPI: f32 = 2.0;

fn summarize(label: &str, samples: &mut [Duration]) {
    samples.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    let total: Duration = samples.iter().sum();
    eprintln!(
        "{label}: n={} mean={:.1}ms p50={:.1}ms p90={:.1}ms max={:.1}ms",
        samples.len(),
        ms(total) / samples.len() as f64,
        ms(samples[samples.len() / 2]),
        ms(samples[samples.len() * 9 / 10]),
        ms(samples[samples.len() - 1]),
    );
}

#[test]
#[ignore = "needs OP_PERF_DOC pointing at a large .op document"]
fn large_doc_frame_times() {
    let Some(path) = std::env::var_os("OP_PERF_DOC") else {
        eprintln!("OP_PERF_DOC unset; skipping");
        return;
    };
    let json = std::fs::read_to_string(&path).expect("read OP_PERF_DOC");
    let document = jian_ops_schema::load_str(&json)
        .expect("parse OP_PERF_DOC")
        .value;
    let mut host = WidgetHostNative::new();
    host.install_imported_state(EditorState::from_document(document));
    host.fit_content_to_viewport(WIDTH, HEIGHT);
    // Optional fixed zoom: fitting a huge page usually lands below the
    // greeking threshold, where text never reaches the shaper.
    if let Some(zoom) = std::env::var("OP_PERF_ZOOM")
        .ok()
        .and_then(|z| z.parse::<f32>().ok())
    {
        let viewport = &mut host.editor_state_mut().viewport;
        viewport.zoom = zoom;
        viewport.pan_x = 0.0;
        viewport.pan_y = 0.0;
    }
    let mut renderer =
        WgpuDesktopRenderer::new_headless(WIDTH as u32, HEIGHT as u32, DPI).expect("renderer");

    let started = Instant::now();
    let paint = |host: &mut WidgetHostNative, renderer: &mut WgpuDesktopRenderer| {
        host.set_now_ms(started.elapsed().as_millis() as u64);
        let t = Instant::now();
        renderer.paint_host_to_rgba8(host).expect("frame");
        t.elapsed()
    };

    let first = paint(&mut host, &mut renderer);
    eprintln!("first frame: {:.1}ms", first.as_secs_f64() * 1000.0);

    let mut still: Vec<Duration> = (0..20).map(|_| paint(&mut host, &mut renderer)).collect();
    summarize("still", &mut still);

    // Hover sweep across the boards: the outline moves, the scene does not.
    let mut hover = Vec::new();
    for i in 0..40 {
        host.apply_cursor_move(300.0 + i as f32 * 30.0, 300.0 + (i % 7) as f32 * 40.0);
        hover.push(paint(&mut host, &mut renderer));
    }
    summarize("hover", &mut hover);

    let mut pan = Vec::new();
    for i in 0..40 {
        let dy = if (i / 10) % 2 == 0 { 24.0 } else { -24.0 };
        host.apply_pan_gesture(WIDTH * 0.6, HEIGHT * 0.5, 0.0, dy, WIDTH, HEIGHT);
        pan.push(paint(&mut host, &mut renderer));
    }
    summarize("pan", &mut pan);

    // A one-way fling keeps exposing new content, so the pan layer has to
    // be re-recorded as the viewport leaves it.
    let mut fling = Vec::new();
    for _ in 0..60 {
        host.apply_pan_gesture(WIDTH * 0.6, HEIGHT * 0.5, 0.0, 40.0, WIDTH, HEIGHT);
        fling.push(paint(&mut host, &mut renderer));
    }
    summarize("fling", &mut fling);
    let viewport = &host.editor_state().viewport;
    eprintln!(
        "viewport after fling: pan=({}, {})",
        viewport.pan_x, viewport.pan_y
    );
    let (blits, scrolls, builds) = host.pan_cache_stats();
    eprintln!("pan layer: blits={blits} rebuilds={scrolls} builds={builds}");

    // The last gesture frame against a cold full repaint of the same view.
    host.apply_pan_gesture(WIDTH * 0.6, HEIGHT * 0.5, 0.0, 40.0, WIDTH, HEIGHT);
    host.set_now_ms(started.elapsed().as_millis() as u64);
    let hot = renderer.paint_host_to_rgba8(&mut host).expect("hot frame");
    host.set_now_ms(started.elapsed().as_millis() as u64 + 60_000);
    let cold = renderer.paint_host_to_rgba8(&mut host).expect("cold frame");
    let differing = hot
        .chunks_exact(4)
        .zip(cold.chunks_exact(4))
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 24))
        .count();
    eprintln!(
        "layer vs direct: {differing} of {} pixels differ",
        hot.len() / 4
    );

    if let Some(out) = std::env::var_os("OP_PERF_PNG") {
        let rgba = renderer.paint_host_to_rgba8(&mut host).expect("capture");
        let (w, h) = renderer.physical_size();
        let png = op_host_native::encode_rgba8_to_png(&rgba, w, h).expect("png");
        std::fs::write(out, png).expect("write png");
    }
}

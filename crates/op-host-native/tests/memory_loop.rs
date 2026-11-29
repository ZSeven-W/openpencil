//! RSS stability test across repeated `wgpu` offscreen paint and teardown loops.

#![cfg(feature = "desktop-host")]

mod common;

use common::{setup_headless_renderer, wgpu_memory_cycle};

#[test]
fn teardown_loop_no_memory_growth() {
    let mut sys = sysinfo::System::new();
    let pid = sysinfo::Pid::from_u32(std::process::id());

    // Warmup GPU pipelines, device caches, and allocator slabs.
    wgpu_memory_cycle(20, 256);

    sys.refresh_process(pid);
    let initial_rss = sys.process(pid).map(|p| p.memory()).unwrap_or(0);
    assert!(initial_rss > 0, "sysinfo did not report initial RSS");

    // Repeated teardown idempotence + real offscreen wgpu frame cycles.
    for _ in 0..10 {
        let mut renderer = setup_headless_renderer();
        renderer.teardown().expect("teardown #1");
        renderer.teardown().expect("teardown #2");
        renderer.teardown().expect("teardown #3");
    }
    wgpu_memory_cycle(50, 256);

    std::thread::sleep(std::time::Duration::from_millis(50));

    sys.refresh_process(pid);
    let final_rss = sys.process(pid).map(|p| p.memory()).unwrap_or(0);

    // Steady-state growth allowance (15% or 16 MiB floor to absorb driver command-buffer pooling).
    let budget_pct = initial_rss + (initial_rss * 15) / 100;
    let budget_floor = initial_rss + 16 * 1024 * 1024;
    let budget = budget_pct.max(budget_floor);
    assert!(
        final_rss <= budget,
        "RSS grew > budget across wgpu loops: {initial_rss} -> {final_rss} (budget {budget})"
    );
}

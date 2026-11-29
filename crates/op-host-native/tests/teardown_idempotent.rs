//! Idempotence tests for `WgpuDesktopRenderer` lifecycle and teardown hooks.

#![cfg(feature = "desktop-host")]

mod common;

use common::setup_headless_renderer;

#[test]
fn teardown_three_times_no_panic() {
    let mut renderer = setup_headless_renderer();
    renderer.teardown().expect("first teardown");
    renderer.teardown().expect("second teardown");
    renderer.teardown().expect("third teardown");
}

#[test]
fn lifecycle_hooks_are_idempotent() {
    let mut renderer = setup_headless_renderer();
    assert!(!renderer
        .recover_if_device_lost()
        .expect("no-op recovery #1"));
    assert!(!renderer
        .recover_if_device_lost()
        .expect("no-op recovery #2"));
    renderer.resize(640, 480).expect("resize #1");
    renderer.resize(640, 480).expect("resize #2");
    renderer.set_dpi(2.0).expect("set_dpi #1");
    renderer.set_dpi(2.0).expect("set_dpi #2");
    renderer.teardown().expect("teardown #1");
    renderer.teardown().expect("teardown #2");
}

#[test]
fn drop_after_teardown_is_safe() {
    let mut renderer = setup_headless_renderer();
    renderer.teardown().expect("explicit teardown");
    drop(renderer);
}

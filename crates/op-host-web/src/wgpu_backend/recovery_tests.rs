use super::*;

#[test]
fn healthy_frames_render() {
    assert_eq!(RecoveryFlags::default().gate(false), FrameGate::Render);
}

#[test]
fn a_lost_device_starts_one_rebuild_and_skips_frames_until_it_lands() {
    let mut f = RecoveryFlags::default();
    assert_eq!(f.gate(true), FrameGate::StartRecovery);
    f.on_recovery_started();
    assert_eq!(f.gate(true), FrameGate::Skip);
    f.on_recovery_finished(true);
    // The new context is healthy again.
    assert_eq!(f.gate(false), FrameGate::Render);
}

#[test]
fn webgl_context_loss_waits_for_the_browser_restore() {
    let mut f = RecoveryFlags::default();
    f.on_context_lost();
    assert_eq!(f.gate(false), FrameGate::Skip);
    f.on_context_restored();
    assert_eq!(f.gate(false), FrameGate::StartRecovery);
}

#[test]
fn failed_rebuilds_retry_then_give_up_until_a_new_loss_event() {
    let mut f = RecoveryFlags::default();
    f.on_frame_lost();
    for _ in 0..MAX_RECOVERY_ATTEMPTS {
        assert_eq!(f.gate(false), FrameGate::StartRecovery);
        f.on_recovery_started();
        f.on_recovery_finished(false);
    }
    assert_eq!(f.gate(false), FrameGate::Skip);
    f.on_context_lost();
    f.on_context_restored();
    assert_eq!(f.gate(false), FrameGate::StartRecovery);
}

#[test]
fn only_surface_and_device_loss_count_as_loss() {
    use super::super::WgpuWebError;
    assert!(is_loss_error(&WgpuWebError::Gpu(
        jian_gpu::GpuError::SurfaceLost
    )));
    assert!(is_loss_error(&WgpuWebError::Gpu(
        jian_gpu::GpuError::DeviceLost {
            epoch: 1,
            reason: "reset".into()
        }
    )));
    assert!(!is_loss_error(&WgpuWebError::Gpu(
        jian_gpu::GpuError::SurfaceOutdated
    )));
    assert!(!is_loss_error(&WgpuWebError::WindowUnavailable));
}

//! Per-frame paint pass for the desktop runner — routes through the
//! [`op_host_native::DesktopRenderer`] seam so UI/editor code stays
//! decoupled from `wgpu` surface internals.

use op_host_native::{DesktopRenderer, WidgetHostNative};

/// Paint pass — clear, scale by DPI, dispatch to the widget host, and present.
/// Returns `true` when a frame was actually presented to the swapchain.
pub fn paint(
    renderer: &mut DesktopRenderer,
    host: &mut WidgetHostNative,
    viewport_width: f32,
    viewport_height: f32,
) -> bool {
    renderer.paint_with_host(host, viewport_width, viewport_height)
}

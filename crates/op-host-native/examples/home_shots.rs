//! Offscreen Studio Home screenshots through the production paint path.
//!
//! Renders the Home surface at the two reference viewports, plus top,
//! mid-scroll, and bottom captures at short desktop and stacked viewports.
//! Includes the compact phone composition and both light and dark themes.
//! Writes PNGs so the design can be compared against the approved
//! prototype captures without opening a window. Multi-frame
//! painting lets the lazy image decodes (brand mark, template previews)
//! resolve before the capture frame.
//!
//! Run with:
//! ```text
//! cargo run -p op-host-native --features gl-host --example home_shots -- <out_dir>
//! ```

use op_editor_ui::widgets::home_surface::{model_chip_label, model_chip_width, HomeSurface};
use op_host_native::widget_host::WidgetHostNative;
use op_host_native::{encode_rgba8_to_png, DecodedImageStore, WgpuDesktopRenderer};

/// `(width, height, name, compact, scroll_fraction)` — `compact` is the
/// phone composition (touch chrome + Compact size class), the same
/// predicate `EditorUiState::compact_layout()` gates the layout branch on.
const VIEWPORTS: [(f32, f32, &str, bool, f32); 9] = [
    (1440.0, 900.0, "home-1440x900", false, 0.0),
    (1180.0, 820.0, "home-1180x820", false, 0.0),
    (1180.0, 620.0, "home-1180x620-top", false, 0.0),
    (1180.0, 620.0, "home-1180x620-mid", false, 0.5),
    (1180.0, 620.0, "home-1180x620-bottom", false, 1.0),
    (840.0, 900.0, "home-840x900-top", false, 0.0),
    (840.0, 900.0, "home-840x900-mid", false, 0.5),
    (840.0, 900.0, "home-840x900-bottom", false, 1.0),
    (390.0, 844.0, "home-390x844-phone", true, 0.0),
];

/// Both themes, so the pair can be compared at the same viewport.
const THEMES: [(op_editor_core::ThemeMode, &str); 2] = [
    (op_editor_core::ThemeMode::Light, "light"),
    (op_editor_core::ThemeMode::Dark, "dark"),
];

fn main() {
    let out_dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/home-shots".into());
    std::fs::create_dir_all(&out_dir).expect("create out dir");
    for ((w, h, base_name, compact, scroll_fraction), (theme, theme_name)) in VIEWPORTS
        .into_iter()
        .flat_map(|vp| THEMES.into_iter().map(move |t| (vp, t)))
    {
        let name: &str = &format!("{base_name}-{theme_name}");
        let mut host = WidgetHostNative::new();
        // The approved prototype capture's state, with a usable chat
        // model selected in each theme.
        host.editor_state_mut().editor_ui.theme_mode = theme;
        host.editor_state_mut().editor_ui.home.visible = true;
        if compact {
            host.editor_state_mut().editor_ui.touch = true;
            host.editor_state_mut().editor_ui.size_class =
                op_editor_core::size_class::EditorSizeClass::Compact;
            // A real document behind the Home takeover, so the 专业 shot
            // proves the phone hands over to the full canvas rather than
            // to an empty placeholder.
            if let Ok(src) = std::fs::read_to_string("packaging/ios/Resources/sample.op") {
                if let Ok(loaded) = op_pen_loader::load_canonical(&src) {
                    host.editor_state_mut().doc = loaded.value;
                    host.editor_state_mut().mark_document_changed();
                }
            }
        }
        host.editor_state_mut().editor_ui.agent_settings.connected[0] = true;
        host.editor_state_mut().chat.available_models = vec![op_editor_core::ModelEntry::new(
            op_editor_core::AgentProvider::ClaudeCode,
            "glm-5.3-flash",
            "GLM 5.3 Flash",
        )];
        host.editor_state_mut().chat.selected_model = 0;
        let max_scroll = HomeSurface::max_scroll_for(
            w,
            h,
            host.editor_state().editor_ui.home.task,
            model_chip_width(&model_chip_label(host.editor_state())),
        );
        host.editor_state_mut().editor_ui.home.scroll_y = max_scroll * scroll_fraction;
        host.set_now_ms(1_000);
        let mut renderer =
            WgpuDesktopRenderer::new_headless(w as u32, h as u32, 2.0).expect("wgpu renderer");
        let mut store = DecodedImageStore::new();
        let mut rgba = Vec::new();
        for frame in 0..6 {
            host.set_now_ms(1_000 + frame * 300);
            rgba = renderer.paint_host_to_rgba8(&mut host).expect("paint home");
            for pending in
                op_editor_ui::widgets::canvas_viewport_image::take_pending_decodes(usize::MAX)
            {
                match op_editor_ui::widgets::canvas_viewport_image::cached_bytes_for(pending.id)
                    .and_then(|bytes| {
                        op_host_native::decode_raster_capped(&bytes, pending.max_edge_px)
                    }) {
                    Some((image, covers)) => {
                        store.install_raster_image(pending.id, image, covers);
                        op_editor_ui::widgets::canvas_viewport_image::mark_decode_done(pending.id);
                    }
                    None => {
                        op_editor_ui::widgets::canvas_viewport_image::mark_decode_failed(pending.id)
                    }
                }
            }
        }
        let (pw, ph) = renderer.physical_size();
        write_png(&rgba, pw, ph, &out_dir, name);

        if compact {
            let professional = op_editor_ui::widgets::HomeSurface::for_editor(host.editor_state())
                .expect("home visible")
                .layout(w, h)
                .professional;
            assert!(host.apply_press(
                professional.origin.x + professional.size.x / 2.0,
                professional.origin.y + professional.size.y / 2.0,
                w,
                h,
            ));
            assert!(!host.editor_state().editor_ui.home.visible);
            let bar = op_editor_ui::widgets::host_canvas_geometry::touch_app_bar_rect(
                host.editor_state(),
                w,
            );
            let fit = op_editor_ui::widgets::MobileAppBar::fit_rect(bar);
            host.apply_press(
                fit.origin.x + fit.size.x / 2.0,
                fit.origin.y + fit.size.y / 2.0,
                w,
                h,
            );
            for frame in 0..4 {
                host.set_now_ms(4_000 + frame * 300);
                rgba = renderer
                    .paint_host_to_rgba8(&mut host)
                    .expect("paint professional");
            }
            write_png(
                &rgba,
                pw,
                ph,
                &out_dir,
                &format!("home-390x844-professional-{theme_name}"),
            );
        }
    }
}

fn write_png(rgba: &[u8], width: u32, height: u32, out_dir: &str, name: &str) {
    let data = encode_rgba8_to_png(rgba, width, height).expect("encode png");
    let target = format!("{out_dir}/{name}.png");
    std::fs::write(&target, &data).expect("write png");
    println!("home-shots: wrote {target}");
}

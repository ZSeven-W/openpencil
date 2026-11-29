//! Pure-Rust scene geometry and viewport-fit helpers for `op-engine-ffi`,
//! plus shared editor safe-area band & fold-preview painters targeting
//! [`op_editor_ui::RenderBackend`] (`jian_render::PainterSceneAdapter`).

use crate::lifecycle::Session;
use op_editor_ui::layout_scene::{SceneNode, ScenePage};
use op_editor_ui::{Point2D, Rect};

/// Recursively find a scene node by id (children are topmost-first).
pub(crate) fn find_node<'a>(children: &'a [SceneNode], id: &str) -> Option<&'a SceneNode> {
    for child in children {
        if child.id == id {
            return Some(child);
        }
        if let Some(hit) = find_node(&child.children, id) {
            return Some(hit);
        }
    }
    None
}

/// Union of a page's top-level node bounds (with the precomputed
/// aggregate cache when present) — the fit-to-view target.
pub(crate) fn page_doc_bounds(page: &ScenePage) -> Rect {
    let mut union: Option<Rect> = None;
    for child in &page.children {
        let bounds = if child.aggregate_bounds_cache != Rect::ZERO {
            child.aggregate_bounds_cache
        } else {
            child.bounds
        };
        union = Some(match union {
            None => bounds,
            Some(acc) => union_rects(&acc, &bounds),
        });
    }
    union.unwrap_or(Rect::ZERO)
}

fn union_rects(a: &Rect, b: &Rect) -> Rect {
    let min_x = a.origin.x.min(b.origin.x);
    let min_y = a.origin.y.min(b.origin.y);
    let max_x = (a.origin.x + a.size.x).max(b.origin.x + b.size.x);
    let max_y = (a.origin.y + a.size.y).max(b.origin.y + b.size.y);
    Rect {
        origin: Point2D::new(min_x, min_y),
        size: Point2D::new(max_x - min_x, max_y - min_y),
    }
}

/// Compute a viewport that fits the active page with breathing room.
pub(crate) fn fit_viewport(session: &mut Session) {
    let Some(page) = session.scene.active_page() else {
        return;
    };
    let bounds = page_doc_bounds(page);
    let (w, h) = session.safe_area_viewport();
    if bounds.size.x <= 0.0 || bounds.size.y <= 0.0 || w <= 0.0 || h <= 0.0 {
        session.viewport_origin = Point2D::ZERO;
        session.zoom = 1.0;
        return;
    }
    let zoom = (w / bounds.size.x).min(h / bounds.size.y) * 0.92;
    let zoom = zoom.clamp(crate::input::MIN_ZOOM, crate::input::MAX_ZOOM);
    let origin = Point2D::new(
        (w - bounds.size.x * zoom) * 0.5 - bounds.origin.x * zoom,
        (h - bounds.size.y * zoom) * 0.5 - bounds.origin.y * zoom,
    );
    // Direct assignment: fitting is not a user interaction, so it must
    // not arm the "keep my view on resize" flag.
    session.viewport_origin = origin;
    session.zoom = zoom;
}

/// Paint touch-chrome side safe-area bands onto any [`op_editor_ui::RenderBackend`].
#[cfg(all(feature = "editor", feature = "wgpu-backend"))]
pub(crate) fn paint_editor_side_bands<B: op_editor_ui::RenderBackend>(
    frame: &mut B,
    state: &op_editor_core::EditorState,
    insets: crate::viewport::OpInsets,
    width: f32,
    height: f32,
) {
    use op_editor_ui::widgets::{home_surface, host_canvas_geometry, mobile_chrome, PaintCx};

    let ui = &state.editor_ui;
    if !ui.touch_chrome() || (insets.left <= 0.0 && insets.right <= 0.0) {
        return;
    }

    let bands = [(-insets.left, insets.left), (width, insets.right)];
    if ui.home.visible {
        let palette = home_surface::StudioPalette::for_mode(ui.effective_theme_mode());
        for (x, band_width) in bands
            .into_iter()
            .filter(|(_, band_width)| *band_width > 0.0)
        {
            frame.fill_rect(Rect::xywh(x, 0.0, band_width, height), palette.page);
            let top = home_surface::HOME_TOPBAR_H.min(height);
            frame.fill_rect(Rect::xywh(x, 0.0, band_width, top), palette.topbar);
            if ui.compact_layout() {
                let bottom = home_surface::HOME_BOTTOM_NAV_H.min(height);
                frame.fill_rect(
                    Rect::xywh(x, height - bottom, band_width, bottom),
                    palette.topbar,
                );
            }
        }
        return;
    }
    if ui.works_reader_visible() {
        return;
    }

    let canvas = host_canvas_geometry::canvas_rect(state, width, height);
    let canvas_bottom = canvas.origin.y + canvas.size.y;
    let canvas_edges = [
        canvas.origin.x <= 0.0,
        canvas.origin.x + canvas.size.x >= width - 0.5,
    ];
    let (top, dock) = mobile_chrome::safe_area_band_colors(state);
    let bar_height = host_canvas_geometry::touch_app_bar_height(state).min(height);
    for ((x, band_width), canvas_touches_edge) in bands.into_iter().zip(canvas_edges) {
        if band_width <= 0.0 {
            continue;
        }
        if let Some(color) = top {
            frame.fill_rect(Rect::xywh(x, 0.0, band_width, bar_height), color);
        }
        if canvas_touches_edge && canvas.size.y > 0.0 {
            op_editor_ui::widgets::paint_canvas_background_extension(
                &mut PaintCx { backend: frame },
                state,
                Rect::xywh(x, canvas.origin.y, band_width, canvas.size.y),
                canvas.origin,
            );
        }
        if let Some(color) = dock {
            let rect = host_canvas_geometry::touch_dock_rect(state, width, height);
            let y = rect.origin.y.max(canvas_bottom);
            frame.fill_rect(Rect::xywh(x, y, band_width, (height - y).max(0.0)), color);
        }
    }
}

/// Paint the foldable-device half-screen document preview onto any
/// [`op_editor_ui::RenderBackend`].
#[cfg(all(feature = "editor", feature = "wgpu-backend"))]
pub(crate) fn paint_fold_preview<B: op_editor_ui::RenderBackend>(
    frame: &mut B,
    host: &mut op_host_native::WidgetHostNative,
    rect: Rect,
) {
    use op_editor_ui::widgets::{canvas_viewport_paint, PaintCx};

    let theme = op_editor_ui::widgets::editor_state_ext::theme_for(&host.editor_state().editor_ui);
    frame.fill_rect(rect, theme.canvas_surface);
    let Some(page) = host.layout_scene().active_page() else {
        return;
    };
    let bounds = page_doc_bounds(page);
    let padding = (rect.size.x.min(rect.size.y) * 0.06).min(20.0);
    if bounds.size.x <= 0.0 || bounds.size.y <= 0.0 {
        return;
    }
    let zoom = ((rect.size.x - padding * 2.0) / bounds.size.x)
        .min((rect.size.y - padding * 2.0) / bounds.size.y);
    let origin = Point2D::new(
        rect.origin.x + (rect.size.x - bounds.size.x * zoom) * 0.5 - bounds.origin.x * zoom,
        rect.origin.y + (rect.size.y - bounds.size.y * zoom) * 0.5 - bounds.origin.y * zoom,
    );
    frame.save();
    frame.clip_rect(rect);
    canvas_viewport_paint::paint_scene_page_without_video_badge(
        &mut PaintCx { backend: frame },
        page,
        origin,
        zoom,
        rect,
    );
    frame.restore();
}

#[cfg(all(test, feature = "editor", feature = "wgpu-backend"))]
mod editor_viewport_tests {
    use super::*;
    use crate::desc::{Callbacks, CreateOptions};
    use crate::render_backend::render_cpu_rgba8;

    const SAMPLE_DOC: &str =
        include_str!("../../op-editor-core/assets/scene_templates/daily-sign-card.op");

    #[test]
    fn keyboard_occlusion_does_not_resize_the_editor_frame() {
        let mut session = Session::new(CreateOptions {
            document: SAMPLE_DOC.to_owned(),
            width: 320.0,
            height: 480.0,
            dpr: 1.0,
            callbacks: Callbacks::default(),
            asset_base: None,
            editor_mode: true,
            documents_root: None,
        })
        .expect("editor session");

        let _ = render_cpu_rgba8(&mut session, 320, 480).expect("warm frame");
        let before = render_cpu_rgba8(&mut session, 320, 480).expect("before frame");

        session.keyboard = 120.0;
        session.sync_editor_keyboard_occlusion();
        let after = render_cpu_rgba8(&mut session, 320, 480).expect("after frame");

        assert_eq!(
            after, before,
            "an unfocused keyboard update must not translate or resize editor chrome"
        );
    }

    #[test]
    fn safe_area_bands_follow_the_active_light_theme() {
        let mut session = Session::new(CreateOptions {
            document: SAMPLE_DOC.to_owned(),
            width: 320.0,
            height: 480.0,
            dpr: 1.0,
            callbacks: Callbacks::default(),
            asset_base: None,
            editor_mode: true,
            documents_root: None,
        })
        .expect("editor session");
        session.insets = crate::viewport::OpInsets {
            top: 24.0,
            right: 10.0,
            bottom: 20.0,
            left: 8.0,
        };
        session
            .editor
            .as_mut()
            .expect("editor host")
            .editor_state_mut()
            .editor_ui
            .theme_mode = op_editor_core::editor_ui_state::ThemeMode::Light;

        let pixels = render_cpu_rgba8(&mut session, 320, 480).expect("light frame");
        let sample = |x: usize, y: usize| {
            let i = (y * 320 + x) * 4;
            [pixels[i], pixels[i + 1], pixels[i + 2]]
        };
        assert_eq!(
            sample(160, 12),
            sample(160, 30),
            "light chrome must stay continuous through the safe band"
        );
        assert!(
            sample(160, 12).iter().all(|channel| *channel > 0xC0),
            "light theme band must stay light"
        );
    }

    #[test]
    fn fold_preview_renders_current_document_above_the_editor() {
        let document = |color: &str| {
            format!(
                r#"{{"version":"1.0.0","children":[{{"type":"rectangle","id":"art",
                    "width":100,"height":100,"fill":[{{"type":"solid","color":"{color}"}}]}}]}}"#
            )
        };
        let mut session = Session::new(CreateOptions {
            document: document("#F04030"),
            width: 480.0,
            height: 720.0,
            dpr: 1.0,
            callbacks: Callbacks::default(),
            asset_base: None,
            editor_mode: true,
            documents_root: None,
        })
        .expect("editor session");
        session.insets.top = 354.0;
        session.fold_preview = Some(Rect::xywh(0.0, 20.0, 480.0, 316.0));
        let sample = 4 * (180 * 480 + 240);
        let pixels = render_cpu_rgba8(&mut session, 480, 720).expect("fold frame 1");
        assert_eq!(&pixels[sample..sample + 3], &[240, 64, 48]);

        let host = session.editor.as_mut().unwrap();
        let edited = jian_ops_schema::load_str(&document("#3040F0"))
            .unwrap()
            .value;
        host.editor_state_mut().replace_document(edited);
        host.mark_editor_state_dirty();
        let pixels = render_cpu_rgba8(&mut session, 480, 720).expect("fold frame 2");
        assert_eq!(&pixels[sample..sample + 3], &[48, 64, 240]);
    }
}

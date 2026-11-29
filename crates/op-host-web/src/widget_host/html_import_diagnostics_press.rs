//! Web arm over the shared HTML-import diagnostics overlay flow.
//!
//! The behaviour lives in
//! `op_editor_ui::widgets::html_import_diagnostics_flow` (the native host
//! drives the same flow); this file only supplies the viewport and the
//! `mark_dirty` tails, matching `missing_fonts_press.rs`.

use super::WidgetHost;
use op_editor_core::html_import_diagnostics::HtmlImportDiagnostic;
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
#[cfg(test)]
use op_editor_ui::Point2D;

impl WidgetHost {
    /// Publish the diagnostics of a finished HTML import and raise the overlay.
    pub(crate) fn show_html_import_diagnostics(&mut self, diagnostics: Vec<HtmlImportDiagnostic>) {
        self.host_show_html_import_diagnostics(diagnostics);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diagnostic(index: usize) -> HtmlImportDiagnostic {
        HtmlImportDiagnostic::new(
            "layout.float_ignored",
            "htmlImport.warn.layout.float_ignored",
            Vec::new(),
            format!("CSS float ignored during structured HTML import {index}"),
        )
    }

    fn host_with_diagnostics(count: usize) -> WidgetHost {
        let mut host = WidgetHost::new();
        host.show_html_import_diagnostics((0..count).map(diagnostic).collect());
        host
    }

    fn control_points(
        host: &WidgetHost,
        viewport_width: f32,
        viewport_height: f32,
    ) -> (Point2D, Point2D) {
        let panel =
            op_editor_ui::widgets::HtmlImportDiagnosticsPanel::for_editor(&host.editor_state)
                .expect("overlay is open");
        let rect = panel.rect(viewport_width, viewport_height);
        let centre = |r: op_editor_ui::Rect| {
            Point2D::new(r.origin.x + r.size.x / 2.0, r.origin.y + r.size.y / 2.0)
        };
        (
            centre(panel.toggle_rect(rect)),
            centre(panel.dismiss_rect(rect)),
        )
    }

    #[test]
    fn publishing_raises_a_collapsed_overlay() {
        let host = host_with_diagnostics(2);
        let ui = &host.editor_state.editor_ui;
        assert!(ui.html_import_diagnostics_open);
        assert!(!ui.html_import_diagnostics_expanded);
        assert_eq!(ui.html_import_diagnostics_total, 2);
    }

    #[test]
    fn a_press_outside_the_card_falls_through() {
        let mut host = host_with_diagnostics(2);
        assert!(!host.dispatch_html_import_diagnostics_press(20.0, 200.0, 1200.0, 800.0));
        assert!(host.editor_state.editor_ui.html_import_diagnostics_open);
    }

    #[test]
    fn dismiss_hides_the_overlay_and_releases_the_rows() {
        let mut host = host_with_diagnostics(3);
        let (_, dismiss) = control_points(&host, 1200.0, 800.0);
        assert!(host.dispatch_html_import_diagnostics_press(dismiss.x, dismiss.y, 1200.0, 800.0));
        assert!(!host.editor_state.editor_ui.html_import_diagnostics_open);
        assert!(host
            .editor_state
            .editor_ui
            .html_import_diagnostics
            .is_empty());
        assert_eq!(host.editor_state.editor_ui.html_import_diagnostics_total, 3);
    }

    #[test]
    fn the_toggle_expands_the_rows() {
        let mut host = host_with_diagnostics(5);
        let (toggle, _) = control_points(&host, 1200.0, 800.0);
        assert!(host.dispatch_html_import_diagnostics_press(toggle.x, toggle.y, 1200.0, 800.0));
        assert!(host.editor_state.editor_ui.html_import_diagnostics_expanded);
    }
}

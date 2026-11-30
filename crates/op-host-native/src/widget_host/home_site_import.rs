//! Studio Home's one-click website import, host arm.
//!
//! A link-only draft turns Send into "Import this site" (see
//! `HomeSendMode::ImportSite`). The press records a request on the shared
//! Home state; the shell that owns the network drains it
//! ([`WidgetHostNative::take_home_site_import_request`]), runs
//! `op_host_services::site_import` off the UI thread, and lands the result
//! through [`WidgetHostNative::finish_home_site_import`]. The imported
//! document goes through the same swap a Home brief uses
//! (`swap_in_document_for_home`: unsaved work is parked for the shell, the
//! transcript starts fresh), and the workspace opens on it with the
//! import's quality report and a transcript line saying what was done.

use super::WidgetHostNative;
use op_editor_core::SiteImportResult;
use op_editor_ui::widgets::host_residual_bridge::HostResidualExt;
use op_editor_ui::widgets::studio_home_flow as home_flow;

impl WidgetHostNative {
    pub(in crate::widget_host) fn home_site_import_press(&mut self) -> bool {
        let Some(url) = op_editor_core::site_import_url(&self.editor_state.editor_ui.home.draft)
        else {
            return false;
        };
        self.home_site_import_queue_shared(&url)
    }

    pub fn take_home_site_import_request(&mut self) -> Option<(u64, String)> {
        self.editor_state.editor_ui.home.site_import.take_request()
    }

    pub fn finish_home_site_import(
        &mut self,
        generation: u64,
        result: Result<SiteImportResult, String>,
    ) -> bool {
        self.finish_home_site_import_shared(generation, result, |host, import| {
            host.open_imported_site(import)
        })
    }

    pub(in crate::widget_host) fn open_imported_site(&mut self, import: SiteImportResult) -> bool {
        let SiteImportResult {
            document,
            summary,
            report,
        } = import;
        if !self.swap_in_document_for_home(*document) {
            return false;
        }
        self.editor_state.mark_document_changed();
        home_flow::finalize_imported_site_workspace(
            &mut self.editor_state,
            &summary,
            report,
            self.now_ms,
            false,
        );
        let (viewport_w, viewport_h) = (self.last_viewport_w, self.last_viewport_h);
        if viewport_w > 0.0 && viewport_h > 0.0 {
            self.apply_workspace_fit(viewport_w, viewport_h);
        }
        self.mark_dirty();
        true
    }
}

#[cfg(test)]
#[path = "home_site_import_tests.rs"]
mod tests;

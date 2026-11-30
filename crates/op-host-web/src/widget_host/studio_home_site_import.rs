//! Studio Home's one-click website import, browser arm.
//!
//! Web twin of native `home_site_import.rs`. A link-only draft turns Send
//! into "Import this site" once the daemon reports it serves the import
//! route (`site_import.available`, set from `GET /api/mcp/server`). The
//! press records a request on the shared Home state; the DOM layer
//! (`studio_web::drain_home_site_import`) POSTs it to the daemon, which runs
//! the same pipeline desktop runs, and lands the reply through
//! [`WidgetHost::finish_home_site_import`].
//!
//! Unlike desktop there is no rescue copy to park the replaced document in
//! (see `studio_home_send.rs`), so the press asks FIRST when the open
//! document has unsaved changes — and swaps nothing until the import has
//! actually succeeded, so a failed fetch leaves the page as it was.

use super::{HomeReplaceIntent, WidgetHost};
use op_editor_core::SiteImportResult;
use op_editor_ui::widgets::host_residual_bridge::HostResidualExt;
use op_editor_ui::widgets::studio_home_flow as home_flow;

impl WidgetHost {
    pub(in crate::widget_host) fn home_site_import_press(
        &mut self,
        discard_confirmed: bool,
    ) -> bool {
        let Some(url) = op_editor_core::site_import_url(&self.editor_state.editor_ui.home.draft)
        else {
            return false;
        };
        let blank = op_editor_core::blank_starter::active_page_is_blank_starter(&self.editor_state);
        if !discard_confirmed && !blank && self.editor_state.is_dirty() {
            self.home_replace_confirm = Some(HomeReplaceIntent::ImportSite);
            return false;
        }
        self.home_site_import_queue_shared(&url)
    }

    pub fn finish_home_site_import(
        &mut self,
        generation: u64,
        result: Result<SiteImportResult, String>,
    ) -> bool {
        self.finish_home_site_import_shared(generation, result, |host, import| {
            host.open_imported_site(import);
            true
        })
    }

    pub fn take_home_site_import_request(&mut self) -> Option<(u64, String)> {
        self.editor_state.editor_ui.home.site_import.take_request()
    }

    fn open_imported_site(&mut self, import: SiteImportResult) {
        let SiteImportResult {
            document,
            summary,
            report,
        } = import;
        self.install_home_document(*document, false);
        home_flow::finalize_imported_site_workspace(
            &mut self.editor_state,
            &summary,
            report,
            self.now_ms,
            true,
        );
        let (viewport_w, viewport_h) = (self.last_viewport_w, self.last_viewport_h);
        if viewport_w > 0.0 && viewport_h > 0.0 {
            self.apply_workspace_fit(viewport_w, viewport_h);
        }
    }
}

#[cfg(test)]
#[path = "studio_home_site_import_tests.rs"]
mod tests;

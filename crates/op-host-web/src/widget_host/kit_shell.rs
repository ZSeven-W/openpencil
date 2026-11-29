//! Retained [`EditorKitShell`] mount and `jian_kit::Theme` / `Density`
//! synchronization on the web `WidgetHost`.

use super::WidgetHost;
use op_editor_ui::kit_panels::{
    EditorKitHostMount, KitPanelResult, KitShellSurface, PaintBridgeOutput,
};
use op_editor_ui::{Rect, RenderBackend};

impl WidgetHost {
    /// Mount (if needed) and synchronize the web host's [`EditorKitHostMount`]
    /// with the live `EditorState` theme mode and density.
    #[allow(dead_code)]
    pub fn web_kit_shell(&mut self) -> KitPanelResult<&mut EditorKitHostMount> {
        let state = &self.editor_state;
        if self.kit_shell.is_none() {
            self.kit_shell = Some(EditorKitHostMount::from_editor(state)?);
        }
        let mounted = self.kit_shell.as_mut().expect("web kit_shell mounted");
        let _ = mounted.sync_theme_and_density(state);
        Ok(mounted)
    }

    /// Paint the mounted web [`EditorKitShell`] onto `backend` at `viewport`.
    #[allow(dead_code)]
    pub fn paint_web_kit_shell(
        &mut self,
        surface: KitShellSurface,
        backend: &mut dyn RenderBackend,
        viewport: Rect,
    ) -> KitPanelResult<PaintBridgeOutput> {
        let mounted = self.web_kit_shell()?;
        mounted.set_surface(surface);
        mounted.paint_into(backend, viewport)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::ThemeMode;
    use op_editor_ui::kit_panels::{ElementId, KitThemeMode};

    #[test]
    fn web_host_mounts_syncs_and_paints_editor_kit_shell() {
        let mut host = WidgetHost::new();
        host.editor_state.editor_ui.theme_mode = ThemeMode::Dark;
        let kit_theme = host
            .web_kit_shell()
            .expect("mount web EditorKitShell")
            .kit_theme();
        assert_eq!(kit_theme.mode, KitThemeMode::Dark);

        let mut adapter = jian_render::PainterSceneAdapter::new(1280, 760, 1.0);
        let out = host
            .paint_web_kit_shell(
                KitShellSurface::TokensExportAi,
                &mut adapter,
                Rect::xywh(0.0, 0.0, 1280.0, 760.0),
            )
            .expect("paint web EditorKitShell");
        assert!(!adapter.scene().ops.is_empty());
        assert!(out
            .element_bounds
            .contains_key(&ElementId::from("op-kit-shell")));
    }
}

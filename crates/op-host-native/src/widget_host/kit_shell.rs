//! Retained [`EditorKitShell`] mount and `jian_kit::Theme` / `Density`
//! synchronization on `WidgetHostNative`.

use super::WidgetHostNative;
use op_editor_ui::kit_panels::{
    EditorKitHostMount, KitPanelResult, KitShellSurface, PaintBridgeOutput,
};
use op_editor_ui::{Rect, RenderBackend};

impl WidgetHostNative {
    /// Lazily mount and return the retained Wave 7 [`EditorKitHostMount`],
    /// synchronized to the host's live `EditorState` theme & touch density.
    pub fn ensure_kit_shell(&mut self) -> KitPanelResult<&mut EditorKitHostMount> {
        if self.kit_shell.is_none() {
            self.kit_shell = Some(EditorKitHostMount::from_editor(&self.editor_state)?);
        }
        let mount = self.kit_shell.as_mut().expect("kit_shell initialized");
        let _ = mount.sync_theme_and_density(&self.editor_state);
        Ok(mount)
    }

    /// Propagate `EditorState` theme mode & density changes into the mounted
    /// `EditorKitShell` if it has been initialized.
    pub(in crate::widget_host) fn sync_kit_shell_if_mounted(&mut self) {
        if let Some(mount) = self.kit_shell.as_mut() {
            let _ = mount.sync_theme_and_density(&self.editor_state);
        }
    }

    /// Switch the active surface rendered by the native [`EditorKitShell`].
    pub fn set_kit_shell_surface(&mut self, surface: KitShellSurface) -> KitPanelResult<()> {
        self.ensure_kit_shell()?.set_surface(surface);
        Ok(())
    }

    /// Paint the retained native [`EditorKitShell`] directly into `backend`.
    pub fn paint_kit_shell(
        &mut self,
        backend: &mut dyn RenderBackend,
        bounds: Rect,
    ) -> KitPanelResult<PaintBridgeOutput> {
        self.ensure_kit_shell()?.paint_into(backend, bounds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::ThemeMode;
    use op_editor_ui::kit_panels::{ElementId, KitThemeMode};
    use op_editor_ui::Density;

    #[test]
    fn native_host_mounts_syncs_and_paints_editor_kit_shell() {
        let mut host = WidgetHostNative::new();
        host.editor_state.editor_ui.theme_mode = ThemeMode::Light;
        host.sync_theme_from_editor();

        let theme = host
            .ensure_kit_shell()
            .expect("mount native EditorKitShell")
            .kit_theme();
        assert_eq!(theme.mode, KitThemeMode::Light);

        host.set_kit_shell_surface(KitShellSurface::DevMotionSlides)
            .expect("switch native kit surface");
        let mut adapter = jian_render::PainterSceneAdapter::new(1280, 760, 1.0);
        let out = host
            .paint_kit_shell(&mut adapter, Rect::xywh(0.0, 0.0, 1280.0, 760.0))
            .expect("paint native EditorKitShell");
        assert!(!adapter.scene().ops.is_empty());
        assert!(out
            .element_bounds
            .contains_key(&ElementId::from("op-kit-shell")));
        assert_eq!(
            host.kit_shell.as_ref().expect("mounted").density(),
            Density::Default
        );
    }
}

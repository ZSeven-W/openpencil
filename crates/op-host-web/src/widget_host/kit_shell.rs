//! Retained [`EditorKitShell`] mount and `jian_kit::Theme` / `Density`
//! synchronization on the web `WidgetHost`.

use super::WidgetHost;
use op_editor_ui::kit_panels::{
    EditorKitHostMount, EditorShellMode, KitModifiers, KitMouseButton, KitPanelResult,
    KitShellCommandAction, KitShellIntent, KitShellSurface, PaintBridgeOutput,
};
use op_editor_ui::{Point2D, Rect, RenderBackend};

impl WidgetHost {
    /// Current web shell routing mode (`ClassicFallback` by default, opt-in `KitPrimary`).
    pub fn shell_mode(&self) -> EditorShellMode {
        self.shell_mode
    }

    /// Switch the web host between `ClassicFallback` and `KitPrimary`.
    pub fn set_shell_mode(&mut self, mode: EditorShellMode) {
        self.shell_mode = mode;
        self.mark_dirty();
    }

    /// Select the active [`KitShellSurface`] rendered in `KitPrimary` mode.
    pub fn set_web_kit_shell_surface(&mut self, surface: KitShellSurface) -> KitPanelResult<()> {
        self.web_kit_shell()?.set_surface(surface);
        self.mark_dirty();
        Ok(())
    }

    pub(in crate::widget_host) fn try_paint_web_kit_primary(
        &mut self,
        backend: &mut dyn RenderBackend,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if !self.shell_mode.is_kit_primary() {
            return false;
        }
        let viewport = Rect::xywh(0.0, 0.0, viewport_w.max(1.0), viewport_h.max(1.0));
        self.web_kit_shell()
            .and_then(|mounted| mounted.paint_into(backend, viewport))
            .is_ok()
    }

    pub(in crate::widget_host) fn try_press_web_kit_primary(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<bool> {
        if !self.shell_mode.is_kit_primary() {
            return None;
        }
        let viewport = Rect::xywh(0.0, 0.0, viewport_w.max(1.0), viewport_h.max(1.0));
        let _ = self.layout_web_kit_shell(viewport, 1.0);
        let mods = self.web_kit_modifiers();
        let consumed = self
            .kit_shell
            .as_mut()
            .map(|m| {
                m.dispatch_pointer_down(
                    Point2D::new(x, y),
                    KitMouseButton::Left,
                    mods,
                    1,
                    &mut self.editor_state,
                )
            })
            .unwrap_or(false);
        if consumed {
            self.mark_dirty();
        }
        Some(consumed)
    }

    pub(in crate::widget_host) fn try_release_web_kit_primary(&mut self) -> Option<bool> {
        if !self.shell_mode.is_kit_primary() {
            return None;
        }
        if self.web_kit_shell().is_err() {
            return Some(false);
        }
        let mods = self.web_kit_modifiers();
        let consumed = self
            .kit_shell
            .as_mut()
            .expect("web kit_shell mounted")
            .dispatch_pointer_up_at_last(KitMouseButton::Left, mods, &mut self.editor_state);
        if consumed {
            self.mark_dirty();
        }
        Some(consumed)
    }

    pub(in crate::widget_host) fn try_a11y_web_kit_primary(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<accesskit::TreeUpdate> {
        if !self.shell_mode.is_kit_primary() {
            return None;
        }
        let viewport = Rect::xywh(0.0, 0.0, viewport_w.max(1.0), viewport_h.max(1.0));
        let _ = self.layout_web_kit_shell(viewport, 1.0);
        self.web_kit_accessibility_tree().ok()
    }

    fn web_kit_modifiers(&self) -> KitModifiers {
        let mut m = KitModifiers::empty();
        if self.shift_held {
            m |= KitModifiers::SHIFT;
        }
        if self.alt_held {
            m |= KitModifiers::ALT;
        }
        m
    }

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

    /// Compute retained Taffy layout & hitboxes for the web [`EditorKitShell`].
    #[allow(dead_code)]
    pub fn layout_web_kit_shell(
        &mut self,
        viewport: Rect,
        dpi: f32,
    ) -> KitPanelResult<PaintBridgeOutput> {
        self.web_kit_shell()?.layout(viewport, dpi)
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

    /// Route a web pointer click (down + up) into the mounted [`EditorKitShell`],
    /// mutating `editor_state` and flagging the web host dirty when handled.
    #[allow(dead_code)]
    pub fn route_web_kit_click(
        &mut self,
        position: Point2D,
        button: KitMouseButton,
        modifiers: KitModifiers,
    ) -> KitPanelResult<bool> {
        let _ = self.web_kit_shell()?;
        let mount = self.kit_shell.as_mut().expect("web kit_shell mounted");
        let down =
            mount.dispatch_pointer_down(position, button, modifiers, 1, &mut self.editor_state);
        let up = mount.dispatch_pointer_up(position, button, modifiers, &mut self.editor_state);
        if down || up {
            self.mark_dirty();
        }
        Ok(down || up)
    }

    /// Route a web scroll wheel event into the mounted [`EditorKitShell`].
    #[allow(dead_code)]
    pub fn route_web_kit_wheel(
        &mut self,
        position: Point2D,
        delta_x: f32,
        delta_y: f32,
        modifiers: KitModifiers,
    ) -> KitPanelResult<bool> {
        let _ = self.web_kit_shell()?;
        let mount = self.kit_shell.as_mut().expect("web kit_shell mounted");
        let consumed = mount.dispatch_scroll_wheel(
            position,
            delta_x,
            delta_y,
            modifiers,
            &mut self.editor_state,
        );
        if consumed {
            self.mark_dirty();
        }
        Ok(consumed)
    }

    /// Route a web keyboard key-down event into the mounted [`EditorKitShell`].
    #[allow(dead_code)]
    pub fn route_web_kit_key(
        &mut self,
        key: &str,
        modifiers: KitModifiers,
        repeat: bool,
    ) -> KitPanelResult<bool> {
        let _ = self.web_kit_shell()?;
        let mount = self.kit_shell.as_mut().expect("web kit_shell mounted");
        let consumed = mount.dispatch_key_down(key, modifiers, repeat, &mut self.editor_state);
        if consumed {
            self.mark_dirty();
        }
        Ok(consumed)
    }

    /// Dispatch a typed [`KitShellIntent`] through the web [`EditorKitShell`].
    #[allow(dead_code)]
    pub fn route_web_kit_intent(&mut self, intent: KitShellIntent) -> KitPanelResult<bool> {
        let _ = self.web_kit_shell()?;
        let action = KitShellCommandAction(intent);
        let mount = self.kit_shell.as_mut().expect("web kit_shell mounted");
        let consumed = mount.dispatch_action(&action, &mut self.editor_state);
        if consumed {
            self.mark_dirty();
        }
        Ok(consumed)
    }

    /// Emit the live AccessKit [`accesskit::TreeUpdate`] from the web
    /// [`EditorKitShell`] (consumed by `SpatialAriaMirror`).
    #[allow(dead_code)]
    pub fn web_kit_accessibility_tree(&mut self) -> KitPanelResult<accesskit::TreeUpdate> {
        Ok(self.web_kit_shell()?.accessibility_tree_update())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y_dom::SpatialAriaState;
    use op_editor_core::{ThemeMode, Tool};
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

    #[test]
    fn web_kit_shell_routes_pointer_keyboard_wheel_and_spatial_aria_mirror() {
        let mut host = WidgetHost::new();
        let viewport = Rect::xywh(0.0, 0.0, 1280.0, 760.0);
        let layout = host
            .layout_web_kit_shell(viewport, 1.0)
            .expect("layout web kit shell");
        let text_btn = layout
            .element_bounds
            .get(&ElementId::from("op-kit-tool-text"))
            .copied()
            .expect("toolbar Text button resolved by Taffy");
        let pt = Point2D::new(
            text_btn.origin.x + text_btn.size.x * 0.5,
            text_btn.origin.y + text_btn.size.y * 0.5,
        );

        // Pointer click mutates web EditorState::tool -> Tool::Text.
        assert!(host
            .route_web_kit_click(pt, KitMouseButton::Left, KitModifiers::empty())
            .expect("web kit click"));
        assert_eq!(host.editor_state.tool, Tool::Text);

        // Keyboard shortcut ("f") mutates web EditorState::tool -> Tool::Frame.
        assert!(host
            .route_web_kit_key("f", KitModifiers::empty(), false)
            .expect("web kit key f"));
        assert_eq!(host.editor_state.tool, Tool::Frame);

        // Wheel zoom with Ctrl over the docked CanvasSurface mutates zoom.
        let zoom_before = host.editor_state.viewport.zoom;
        assert!(host
            .route_web_kit_wheel(Point2D::new(640.0, 400.0), 0.0, 40.0, KitModifiers::CONTROL,)
            .expect("web kit wheel zoom"));
        assert!(host.editor_state.viewport.zoom > zoom_before);

        // AccessKit tree feeds SpatialAriaState cleanly.
        let tree = host
            .web_kit_accessibility_tree()
            .expect("web kit a11y tree");
        let mut aria = SpatialAriaState::new();
        let patches = aria.diff(&tree, 1.0, 1.0);
        assert!(!patches.is_empty());
        assert!(!aria.is_empty());
    }
}

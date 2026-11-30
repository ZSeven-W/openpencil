//! Retained [`EditorKitShell`] mount and `jian_kit::Theme` / `Density`
//! synchronization on `WidgetHostNative`.

use super::WidgetHostNative;
use op_editor_ui::kit_panels::{
    EditorKitHostMount, EditorShellMode, KitModifiers, KitMouseButton, KitPanelResult,
    KitShellCommandAction, KitShellIntent, KitShellSurface, PaintBridgeOutput,
};
use op_editor_ui::{Point2D, Rect, RenderBackend};

impl WidgetHostNative {
    /// Active shell routing mode (`KitPrimary` by default, opt-in `ClassicFallback`).
    pub fn shell_mode(&self) -> EditorShellMode {
        self.shell_mode
    }

    /// Switch the native host between `KitPrimary` and `ClassicFallback`.
    pub fn set_shell_mode(&mut self, mode: EditorShellMode) {
        self.shell_mode = mode;
        self.mark_dirty();
    }

    /// Paint the full main-frame editor chrome via [`EditorKitHostMount`] when
    /// [`EditorShellMode::KitPrimary`] is active. Returns `true` when painted.
    pub(in crate::widget_host) fn try_paint_kit_primary(
        &mut self,
        backend: &mut dyn RenderBackend,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if !self.shell_mode.is_kit_primary()
            || EditorKitHostMount::host_overlay_requires_classic_paint(
                &self.editor_state,
                self.preview.is_some(),
            )
        {
            return false;
        }
        let bounds = Rect::xywh(0.0, 0.0, viewport_width.max(1.0), viewport_height.max(1.0));
        self.paint_kit_shell(backend, bounds).is_ok()
    }

    /// Route a primary pointer-down press through [`EditorKitHostMount`] when
    /// `KitPrimary` is active and the press hits an interactive kit control.
    pub(in crate::widget_host) fn try_press_kit_primary(
        &mut self,
        x: f32,
        y: f32,
        _viewport_width: f32,
        _viewport_height: f32,
    ) -> Option<bool> {
        if !self.shell_mode.is_kit_primary() {
            return None;
        }
        let mount = self.kit_shell.as_mut()?;
        let mut mods = KitModifiers::empty();
        if self.shift_held {
            mods |= KitModifiers::SHIFT;
        }
        if self.alt_held {
            mods |= KitModifiers::ALT;
        }
        let handled = mount.try_dispatch_chrome_pointer_down(
            Point2D::new(x, y),
            KitMouseButton::Left,
            mods,
            &mut self.editor_state,
        )?;
        if handled {
            self.mark_editor_state_dirty();
        }
        Some(handled)
    }

    /// Route a primary pointer-up release at the last pointer position when
    /// `KitPrimary` captured the preceding pointer-down.
    pub(in crate::widget_host) fn try_release_kit_primary(&mut self) -> Option<bool> {
        if !self.shell_mode.is_kit_primary() {
            return None;
        }
        let mount = self.kit_shell.as_mut()?;
        let mut mods = KitModifiers::empty();
        if self.shift_held {
            mods |= KitModifiers::SHIFT;
        }
        if self.alt_held {
            mods |= KitModifiers::ALT;
        }
        let handled = mount.try_dispatch_chrome_pointer_up_at_last(
            KitMouseButton::Left,
            mods,
            &mut self.editor_state,
        )?;
        if handled {
            self.mark_editor_state_dirty();
        }
        Some(handled)
    }

    /// Merge the retained [`EditorKitHostMount`] AccessKit subtree into the
    /// host's region + Layer-3 canvas `TreeUpdate` when `KitPrimary` is active.
    pub(in crate::widget_host) fn merge_a11y_kit_primary(
        &mut self,
        viewport_width: f32,
        viewport_height: f32,
        host_tree: accesskit::TreeUpdate,
    ) -> accesskit::TreeUpdate {
        if !self.shell_mode.is_kit_primary() {
            return host_tree;
        }
        let bounds = Rect::xywh(0.0, 0.0, viewport_width.max(1.0), viewport_height.max(1.0));
        let _ = self.layout_kit_shell(bounds, 1.0);
        match self.kit_shell.as_ref() {
            Some(mount) => mount.merge_into_host_a11y_tree(host_tree),
            None => host_tree,
        }
    }

    /// Lazily mount and return the retained Wave 7/8 [`EditorKitHostMount`],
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

    /// Run layout/prepaint on the native [`EditorKitShell`] for `bounds`.
    pub fn layout_kit_shell(
        &mut self,
        bounds: Rect,
        dpi: f32,
    ) -> KitPanelResult<PaintBridgeOutput> {
        self.ensure_kit_shell()?.layout(bounds, dpi)
    }

    /// Paint the retained native [`EditorKitShell`] directly into `backend`.
    pub fn paint_kit_shell(
        &mut self,
        backend: &mut dyn RenderBackend,
        bounds: Rect,
    ) -> KitPanelResult<PaintBridgeOutput> {
        self.ensure_kit_shell()?.paint_into(backend, bounds)
    }

    /// Route a live pointer-down event into the mounted native [`EditorKitShell`]
    /// and propagate any resulting [`EditorState`] mutation.
    pub fn dispatch_kit_shell_pointer_down(
        &mut self,
        position: Point2D,
        button: KitMouseButton,
        modifiers: KitModifiers,
    ) -> KitPanelResult<bool> {
        let _ = self.ensure_kit_shell()?;
        let handled = self
            .kit_shell
            .as_mut()
            .expect("kit_shell mounted")
            .dispatch_pointer_down(position, button, modifiers, 1, &mut self.editor_state);
        if handled {
            self.mark_editor_state_dirty();
        }
        Ok(handled)
    }

    /// Route a live pointer-up event (activating `on_click` handlers) into the
    /// mounted native [`EditorKitShell`] and mutate [`EditorState`].
    pub fn dispatch_kit_shell_pointer_up(
        &mut self,
        position: Point2D,
        button: KitMouseButton,
        modifiers: KitModifiers,
    ) -> KitPanelResult<bool> {
        let _ = self.ensure_kit_shell()?;
        let handled = self
            .kit_shell
            .as_mut()
            .expect("kit_shell mounted")
            .dispatch_pointer_up(position, button, modifiers, &mut self.editor_state);
        if handled {
            self.mark_editor_state_dirty();
        }
        Ok(handled)
    }

    /// Route a live scroll wheel event into the mounted native [`EditorKitShell`].
    pub fn dispatch_kit_shell_scroll_wheel(
        &mut self,
        position: Point2D,
        delta_x: f32,
        delta_y: f32,
        modifiers: KitModifiers,
    ) -> KitPanelResult<bool> {
        let _ = self.ensure_kit_shell()?;
        let handled = self
            .kit_shell
            .as_mut()
            .expect("kit_shell mounted")
            .dispatch_scroll_wheel(
                position,
                delta_x,
                delta_y,
                modifiers,
                &mut self.editor_state,
            );
        if handled {
            self.mark_editor_state_dirty();
        }
        Ok(handled)
    }

    /// Route a live key-down event into the mounted native [`EditorKitShell`].
    pub fn dispatch_kit_shell_key_down(
        &mut self,
        key: &str,
        modifiers: KitModifiers,
        repeat: bool,
    ) -> KitPanelResult<bool> {
        let _ = self.ensure_kit_shell()?;
        let handled = self
            .kit_shell
            .as_mut()
            .expect("kit_shell mounted")
            .dispatch_key_down(key, modifiers, repeat, &mut self.editor_state);
        if handled {
            self.mark_editor_state_dirty();
        }
        Ok(handled)
    }

    /// Dispatch a typed [`KitShellIntent`] action through `jian-ui`'s action
    /// pipeline on the native [`EditorKitShell`].
    pub fn dispatch_kit_shell_intent(&mut self, intent: KitShellIntent) -> KitPanelResult<bool> {
        let _ = self.ensure_kit_shell()?;
        let action = KitShellCommandAction(intent);
        let handled = self
            .kit_shell
            .as_mut()
            .expect("kit_shell mounted")
            .dispatch_action(&action, &mut self.editor_state);
        if handled {
            self.mark_editor_state_dirty();
        }
        Ok(handled)
    }

    /// Emit the live AccessKit [`accesskit::TreeUpdate`] from the retained
    /// native [`EditorKitShell`].
    pub fn kit_shell_accessibility_tree(&mut self) -> KitPanelResult<accesskit::TreeUpdate> {
        Ok(self.ensure_kit_shell()?.accessibility_tree_update())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::{ThemeMode, Tool};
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

    #[test]
    fn native_kit_shell_routes_pointer_wheel_keyboard_and_a11y_into_editor_state() {
        let mut host = WidgetHostNative::new();
        let viewport = Rect::xywh(0.0, 0.0, 1280.0, 760.0);
        let layout = host
            .layout_kit_shell(viewport, 1.0)
            .expect("layout native kit shell");
        let frame_btn = layout
            .element_bounds
            .get(&ElementId::from("op-kit-tool-frame"))
            .copied()
            .expect("toolbar Frame button resolved by Taffy");
        let click_pt = Point2D::new(
            frame_btn.origin.x + frame_btn.size.x * 0.5,
            frame_btn.origin.y + frame_btn.size.y * 0.5,
        );

        // 1. Live pointer click mutates EditorState::tool -> Tool::Frame.
        assert_eq!(host.editor_state.tool, Tool::Select);
        let _ = host
            .dispatch_kit_shell_pointer_down(click_pt, KitMouseButton::Left, KitModifiers::empty())
            .expect("pointer down");
        assert!(host
            .dispatch_kit_shell_pointer_up(click_pt, KitMouseButton::Left, KitModifiers::empty())
            .expect("pointer up"));
        assert_eq!(host.editor_state.tool, Tool::Frame);

        // 2. Live keyboard shortcut ("t") mutates EditorState::tool -> Tool::Text.
        assert!(host
            .dispatch_kit_shell_key_down("t", KitModifiers::empty(), false)
            .expect("key down t"));
        assert_eq!(host.editor_state.tool, Tool::Text);

        // 3. Cmd+K opens palette; Enter executes top command ("insert-frame").
        assert!(host
            .dispatch_kit_shell_key_down("k", KitModifiers::META, false)
            .expect("cmd-k"));
        assert!(host
            .kit_shell
            .as_ref()
            .expect("mounted")
            .command_palette_open());
        assert!(host
            .dispatch_kit_shell_key_down("enter", KitModifiers::empty(), false)
            .expect("enter executes palette command"));
        assert_eq!(host.editor_state.tool, Tool::Frame);

        // 4. Scroll wheel over the docked CanvasSurface mutates EditorState viewport pan.
        let pan_before = host.editor_state.viewport.pan_y;
        assert!(host
            .dispatch_kit_shell_scroll_wheel(
                Point2D::new(640.0, 400.0),
                0.0,
                24.0,
                KitModifiers::empty(),
            )
            .expect("wheel pan"));
        assert!((host.editor_state.viewport.pan_y - (pan_before + 24.0)).abs() < 0.01);

        // 5. Typed Action dispatch mutates state.
        assert!(host
            .dispatch_kit_shell_intent(KitShellIntent::SetTool(Tool::Rect))
            .expect("action dispatch"));
        assert_eq!(host.editor_state.tool, Tool::Rect);

        // 6. Retained Window emits a valid AccessKit TreeUpdate with Toolbar + buttons.
        let tree = host
            .kit_shell_accessibility_tree()
            .expect("kit shell a11y tree");
        assert!(tree
            .nodes
            .iter()
            .any(|(_, node)| node.role() == accesskit::Role::Toolbar));
        assert!(tree
            .nodes
            .iter()
            .any(|(_, node)| node.role() == accesskit::Role::Button));
    }
}

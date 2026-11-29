//! Retained host mount ([`EditorKitHostMount`]) driving live `jian-ui`
//! layout, pointer/wheel/key/action event routing, AccessKit `TreeUpdate`
//! emission, and [`EditorState`] mutation for both `op-host-native` and
//! `op-host-web`.

use std::cell::RefCell;
use std::rc::Rc;

use jian_ui::prelude::*;
use jian_ui::{
    Action, KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ScrollWheelEvent,
};
use op_editor_core::{EditorState, ThemeMode, Tool};

use super::{
    EditorKitShell, KitPanelResult, KitShellSurface, KitTheme, PaintBridgeOutput,
    PREVIEW_DSL_SAMPLE_V1,
};
use crate::{Color, Density, Point2D, Rect, RenderBackend, TextLayout, UiPreferences};

/// Primary editor shell routing mode shared by `op-host-native` and `op-host-web`.
///
/// Defaults safely to [`Self::ClassicFallback`] while allowing opt-in cutover
/// via `OPENPENCIL_SHELL_MODE=kit-primary` (or runtime setter) so the full
/// main-frame chrome, panels, overlays, input routing, and AccessKit tree
/// run directly through [`EditorKitHostMount`] / [`EditorKitShell`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorShellMode {
    /// Retained `jian-ui` / `jian-kit` primary editor shell (`EditorKitShell`).
    KitPrimary,
    /// Default safe classic immediate-mode widget-host composition path.
    #[default]
    ClassicFallback,
}

impl EditorShellMode {
    /// Environment variable controlling the default shell routing mode.
    pub const ENV_VAR: &'static str = "OPENPENCIL_SHELL_MODE";

    /// Parse a configuration string into an [`EditorShellMode`].
    pub fn parse_config(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "kit" | "kit-primary" | "kit_primary" | "kitprimary" | "1" | "true" => Self::KitPrimary,
            _ => Self::ClassicFallback,
        }
    }

    /// Resolve the initial shell mode from [`Self::ENV_VAR`], defaulting safely
    /// to [`Self::ClassicFallback`] when unset or running on `wasm32`.
    pub fn from_env() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::env::var(Self::ENV_VAR)
                .ok()
                .map(|v| Self::parse_config(&v))
                .unwrap_or_default()
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self::ClassicFallback
        }
    }

    /// Returns `true` when [`EditorKitShell`] is the active primary shell.
    pub const fn is_kit_primary(self) -> bool {
        matches!(self, Self::KitPrimary)
    }
}

/// Domain-level intent emitted by interactive [`EditorKitShell`] widgets
/// (toolbar buttons, keyboard shortcuts, command palette, scroll wheel) and
/// applied to live [`EditorState`] by [`EditorKitHostMount`].
#[derive(Debug, Clone, PartialEq)]
pub enum KitShellIntent {
    /// Switch active editor canvas tool.
    SetTool(Tool),
    /// Multiply viewport zoom by a relative scale delta (scroll wheel zoom).
    ZoomDelta(f32),
    /// Pan the canvas viewport by logical delta `(dx, dy)`.
    PanDelta(f32, f32),
    /// Reset viewport zoom/pan to fit.
    ZoomToFit,
    /// Toggle WCAG AAA high-contrast accessibility mode.
    ToggleHighContrast,
    /// Switch active primary workspace surface.
    SwitchSurface(KitShellSurface),
    /// Open or close the command palette overlay.
    SetCommandPaletteOpen(bool),
    /// Execute a command palette action by id.
    ExecuteCommand(String),
}

/// Shared interior-mutable intent queue connecting [`EditorKitShell`] views
/// to their owning [`EditorKitHostMount`].
pub type KitShellIntentQueue = Rc<RefCell<Vec<KitShellIntent>>>;

/// Typed `jian-ui` [`Action`] allowing hosts or keymaps to dispatch
/// [`KitShellIntent`] directly through [`Window::dispatch_action`].
#[derive(Debug, Clone, PartialEq)]
pub struct KitShellCommandAction(pub KitShellIntent);

impl Action for KitShellCommandAction {
    fn name(&self) -> &'static str {
        "op_editor_ui::KitShellCommandAction"
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn boxed_clone(&self) -> Box<dyn Action> {
        Box::new(self.clone())
    }
}

/// Lightweight no-op [`RenderBackend`] used when running layout/prepaint
/// without an active GPU painter (e.g. headless event routing or a11y refresh).
struct LayoutOnlyPainter {
    dpi: f32,
}

impl RenderBackend for LayoutOnlyPainter {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {}
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {}
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn save(&mut self) {}
    fn restore(&mut self) {}
    fn translate(&mut self, _: Point2D) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        self.dpi
    }
}

/// Host-side retained container mounting [`EditorKitShell`] inside
/// `op-host-native` and `op-host-web` with persistent [`Window`] layout,
/// live pointer/wheel/key/action routing into [`EditorState`], automatic
/// [`KitTheme`] / [`Density`] synchronization, and AccessKit `TreeUpdate`
/// emission.
pub struct EditorKitHostMount {
    app: App,
    window: Window,
    shell: Entity<EditorKitShell>,
    intents: KitShellIntentQueue,
    last_bounds: Rect,
    last_dpi: f32,
    last_pointer: Point2D,
    last_mode: ThemeMode,
    last_touch: bool,
    last_high_contrast: bool,
    has_laid_out: bool,
}

impl EditorKitHostMount {
    /// Mount a new retained [`EditorKitShell`] initialized from `state`.
    pub fn from_editor(state: &EditorState) -> KitPanelResult<Self> {
        let mut app = App::new();
        let touch = state.editor_ui.touch_chrome();
        let mode = state.editor_ui.effective_theme_mode();
        let prefs = UiPreferences {
            density: if touch {
                Density::Touch
            } else {
                Density::Default
            },
            ..UiPreferences::default()
        };
        let intents: KitShellIntentQueue = Rc::new(RefCell::new(Vec::new()));
        let op_view = OpDslView::from_source(PREVIEW_DSL_SAMPLE_V1)?;
        let shell_intents = Rc::clone(&intents);
        let shell = app.new_entity(|cx| {
            EditorKitShell::from_editor_with_op_view_and_intents(
                state,
                op_view,
                prefs,
                shell_intents,
                cx,
            )
        });
        let mut window = Window::new(1280.0, 760.0, 1.0);
        window.set_root_view(shell.clone());
        Ok(Self {
            app,
            window,
            shell,
            intents,
            last_bounds: Rect::xywh(0.0, 0.0, 1280.0, 760.0),
            last_dpi: 1.0,
            last_pointer: Point2D::new(0.0, 0.0),
            last_mode: mode,
            last_touch: touch,
            last_high_contrast: false,
            has_laid_out: false,
        })
    }

    /// Synchronize [`ThemeMode`], [`Density`], and toolbar chrome readout
    /// whenever `state` changes.
    pub fn sync_theme_and_density(&mut self, state: &EditorState) -> KitTheme {
        let mode = state.editor_ui.effective_theme_mode();
        let touch = state.editor_ui.touch_chrome();
        let mode_changed = mode != self.last_mode || touch != self.last_touch;
        let tool_name = format!("{:?}", state.tool);
        let zoom_pct = (state.viewport.zoom * 100.0).round().max(1.0) as u32;
        let node_count = state.active_children().len();
        let chrome_stale = {
            let chrome = self.shell.read(&self.app).chrome.read(&self.app);
            chrome.active_tool != tool_name
                || chrome.zoom_percent != zoom_pct
                || chrome.node_count != node_count
        };
        if mode_changed || chrome_stale {
            self.last_mode = mode;
            self.last_touch = touch;
            let shell = self.shell.clone();
            shell.update(&mut self.app, |s, cx| {
                s.sync_from_editor(state, cx);
            });
            self.app.flush_effects();
        }
        self.kit_theme()
    }

    /// Update high-contrast accessibility preference on the mounted shell.
    pub fn set_high_contrast(&mut self, high_contrast: bool, state: &EditorState) -> KitTheme {
        if high_contrast != self.last_high_contrast {
            self.last_high_contrast = high_contrast;
            let shell = self.shell.clone();
            shell.update(&mut self.app, |s, cx| {
                s.preferences.prefers_high_contrast = high_contrast;
                s.sync_from_editor(state, cx);
            });
            self.app.flush_effects();
        }
        self.kit_theme()
    }

    /// Current resolved [`KitTheme`] of the mounted shell.
    pub fn kit_theme(&self) -> KitTheme {
        self.shell.read(&self.app).kit_theme()
    }

    /// Current resolved [`Density`] of the mounted shell.
    pub fn density(&self) -> Density {
        self.shell.read(&self.app).preferences.density
    }

    /// Active workspace surface rendered by the mounted shell.
    pub fn active_surface(&self) -> KitShellSurface {
        self.shell.read(&self.app).active_surface
    }

    /// Whether the command palette overlay is currently open.
    pub fn command_palette_open(&self) -> bool {
        let palette = self.shell.read(&self.app).command_palette.clone();
        palette.read(&self.app).open
    }

    /// Switch active primary shell surface.
    pub fn set_surface(&mut self, surface: KitShellSurface) {
        let shell = self.shell.clone();
        shell.update(&mut self.app, |s, cx| {
            s.set_surface(surface, cx);
        });
        self.app.flush_effects();
    }

    /// Look up the resolved screen-space bounds of a keyed element from the
    /// most recent layout/paint frame.
    pub fn element_bounds(&self, id: &str) -> Option<Rect> {
        self.window.element_bounds(&ElementId::from(id.to_owned()))
    }

    /// Build the latest AccessKit [`accesskit::TreeUpdate`] directly from the
    /// retained `jian-ui` [`Window`].
    pub fn accessibility_tree_update(&self) -> accesskit::TreeUpdate {
        self.window.build_a11y_tree_update()
    }

    /// Run Taffy layout + prepaint into the retained [`Window`] without
    /// issuing GPU draw commands, refreshing hitboxes, listeners, and a11y.
    pub fn layout(&mut self, bounds: Rect, dpi_scale: f32) -> KitPanelResult<PaintBridgeOutput> {
        let mut noop = LayoutOnlyPainter {
            dpi: dpi_scale.max(0.25),
        };
        self.paint_into(&mut noop, bounds)
    }

    /// Paint the mounted [`EditorKitShell`] directly into `backend` within
    /// `bounds`, preserving hitboxes, focus, listeners, and AccessKit nodes on
    /// the retained [`Window`].
    pub fn paint_into(
        &mut self,
        backend: &mut dyn RenderBackend,
        bounds: Rect,
    ) -> KitPanelResult<PaintBridgeOutput> {
        let dpi = backend.dpi_scale().max(0.25);
        self.last_bounds = bounds;
        self.last_dpi = dpi;
        self.window
            .resize(bounds.size.x.max(1.0), bounds.size.y.max(1.0), dpi);
        let kit_theme = self.kit_theme();
        self.window.a11y_preferences_mut().prefers_high_contrast = matches!(
            kit_theme.mode,
            jian_kit::ThemeMode::HighContrastDark | jian_kit::ThemeMode::HighContrastLight
        );
        let any_view = AnyView::new(self.shell.clone());
        let mut root_el = any_view.render(&mut self.window, &mut self.app);
        let portal_count = self.window.render_element_embedded(
            &mut root_el,
            bounds.origin,
            &mut self.app,
            backend,
        )?;
        self.has_laid_out = true;
        Ok(PaintBridgeOutput {
            portal_count,
            element_bounds: self.window.all_element_bounds().clone(),
            a11y_tree: self.window.build_a11y_tree_update(),
        })
    }

    fn ensure_layout_ready(&mut self) {
        if !self.has_laid_out {
            let _ = self.layout(self.last_bounds, self.last_dpi);
        }
    }

    fn canvas_surface_snapshot(&self) -> (Point2D, f32) {
        let dock = self.shell.read(&self.app).dock.clone();
        let canvas = dock.read(&self.app).canvas.clone();
        let cs = canvas.read(&self.app);
        (cs.pan, cs.zoom)
    }

    fn sync_canvas_surface_delta(&self, before: (Point2D, f32), state: &mut EditorState) -> bool {
        let (after_pan, after_zoom) = self.canvas_surface_snapshot();
        let dpan_x = after_pan.x - before.0.x;
        let dpan_y = after_pan.y - before.0.y;
        let zoom_changed = before.1 > 0.0 && (after_zoom - before.1).abs() > f32::EPSILON;
        let pan_changed = dpan_x.abs() > f32::EPSILON || dpan_y.abs() > f32::EPSILON;
        if !pan_changed && !zoom_changed {
            return false;
        }
        state.viewport.pan_x += dpan_x;
        state.viewport.pan_y += dpan_y;
        if zoom_changed {
            state.viewport.zoom = (state.viewport.zoom * (after_zoom / before.1)).clamp(0.05, 64.0);
        }
        true
    }

    /// Most recent pointer coordinate dispatched through this mount.
    pub fn last_pointer(&self) -> Point2D {
        self.last_pointer
    }

    /// Route a pointer move event through the retained `jian-ui` [`Window`],
    /// updating hover states and applying any emitted intents or canvas
    /// drag-pan deltas to `state`.
    pub fn dispatch_pointer_move(
        &mut self,
        position: Point2D,
        modifiers: Modifiers,
        state: &mut EditorState,
    ) -> bool {
        self.last_pointer = position;
        self.ensure_layout_ready();
        let canvas_before = self.canvas_surface_snapshot();
        let handled = self.window.dispatch_mouse_move(
            MouseMoveEvent {
                position,
                modifiers,
            },
            &mut self.app,
        );
        let applied = self.apply_pending_intents(state);
        let synced = !applied && self.sync_canvas_surface_delta(canvas_before, state);
        handled || applied || synced
    }

    /// Route a pointer down event through the retained `jian-ui` [`Window`],
    /// applying any emitted intents to `state`.
    pub fn dispatch_pointer_down(
        &mut self,
        position: Point2D,
        button: MouseButton,
        modifiers: Modifiers,
        click_count: u32,
        state: &mut EditorState,
    ) -> bool {
        self.last_pointer = position;
        self.ensure_layout_ready();
        let handled = self.window.dispatch_mouse_down(
            MouseDownEvent {
                position,
                button,
                modifiers,
                click_count,
            },
            &mut self.app,
        );
        let applied = self.apply_pending_intents(state);
        handled || applied
    }

    /// Route a pointer up event at the most recent pointer coordinate.
    pub fn dispatch_pointer_up_at_last(
        &mut self,
        button: MouseButton,
        modifiers: Modifiers,
        state: &mut EditorState,
    ) -> bool {
        let pos = self.last_pointer;
        self.dispatch_pointer_up(pos, button, modifiers, state)
    }

    /// Route a pointer up event (firing `on_click` on hit widgets) through the
    /// retained `jian-ui` [`Window`], applying any emitted intents to `state`.
    pub fn dispatch_pointer_up(
        &mut self,
        position: Point2D,
        button: MouseButton,
        modifiers: Modifiers,
        state: &mut EditorState,
    ) -> bool {
        self.ensure_layout_ready();
        let handled = self.window.dispatch_mouse_up(
            MouseUpEvent {
                position,
                button,
                modifiers,
            },
            &mut self.app,
        );
        let applied = self.apply_pending_intents(state);
        handled || applied
    }

    /// Route a scroll wheel event through the retained `jian-ui` [`Window`],
    /// applying zoom/pan intents or canvas surface deltas to `state`.
    pub fn dispatch_scroll_wheel(
        &mut self,
        position: Point2D,
        delta_x: f32,
        delta_y: f32,
        modifiers: Modifiers,
        state: &mut EditorState,
    ) -> bool {
        self.ensure_layout_ready();
        let canvas_before = self.canvas_surface_snapshot();
        let handled = self.window.dispatch_scroll_wheel(
            ScrollWheelEvent {
                position,
                delta_x,
                delta_y,
                modifiers,
            },
            &mut self.app,
        );
        let applied = self.apply_pending_intents(state);
        let synced = !applied && self.sync_canvas_surface_delta(canvas_before, state);
        handled || applied || synced
    }

    /// Route a keyboard key-down event through the retained `jian-ui` [`Window`],
    /// applying tool/palette/command intents to `state`.
    pub fn dispatch_key_down(
        &mut self,
        key: &str,
        modifiers: Modifiers,
        repeat: bool,
        state: &mut EditorState,
    ) -> bool {
        self.ensure_layout_ready();
        let handled = self.window.dispatch_key_down(
            KeyDownEvent {
                keystroke: Keystroke::new(key, modifiers),
                raw_key: key.to_owned(),
                repeat,
            },
            &mut self.app,
        );
        let applied = self.apply_pending_intents(state);
        handled || applied
    }

    /// Route a typed [`Action`] through the retained `jian-ui` [`Window`],
    /// applying any emitted intents to `state`.
    pub fn dispatch_action(&mut self, action: &dyn Action, state: &mut EditorState) -> bool {
        self.ensure_layout_ready();
        let handled = self.window.dispatch_action(action, &mut self.app);
        let applied = self.apply_pending_intents(state);
        handled || applied
    }

    /// Drain all queued [`KitShellIntent`]s and apply them to `state`,
    /// returning `true` if any intent mutated state or shell chrome.
    pub fn apply_pending_intents(&mut self, state: &mut EditorState) -> bool {
        let pending: Vec<KitShellIntent> = self.intents.borrow_mut().drain(..).collect();
        if pending.is_empty() {
            return false;
        }
        let mut changed = false;
        for intent in pending {
            changed |= self.apply_single_intent(intent, state);
        }
        if changed {
            let _ = self.sync_theme_and_density(state);
            let _ = self.layout(self.last_bounds, self.last_dpi);
        }
        changed
    }

    fn apply_single_intent(&mut self, intent: KitShellIntent, state: &mut EditorState) -> bool {
        match intent {
            KitShellIntent::SetTool(tool) => {
                crate::accessibility_regions::set_tool(state, tool);
                true
            }
            KitShellIntent::ZoomDelta(delta_y) => {
                let factor = (1.0 - delta_y * 0.0025).clamp(0.5, 2.0);
                state.viewport.zoom = (state.viewport.zoom * factor).clamp(0.05, 64.0);
                true
            }
            KitShellIntent::PanDelta(dx, dy) => {
                state.viewport.pan_x -= dx;
                state.viewport.pan_y -= dy;
                true
            }
            KitShellIntent::ZoomToFit => {
                state.viewport.zoom = 1.0;
                state.viewport.pan_x = 0.0;
                state.viewport.pan_y = 0.0;
                true
            }
            KitShellIntent::ToggleHighContrast => {
                let next = !self.last_high_contrast;
                let _ = self.set_high_contrast(next, state);
                true
            }
            KitShellIntent::SwitchSurface(surface) => {
                self.set_surface(surface);
                true
            }
            KitShellIntent::SetCommandPaletteOpen(open) => {
                let palette = self.shell.read(&self.app).command_palette.clone();
                palette.update(&mut self.app, |p, cx| {
                    if open {
                        p.open(cx);
                    } else {
                        p.close(cx);
                    }
                });
                self.app.flush_effects();
                true
            }
            KitShellIntent::ExecuteCommand(cmd_id) => match cmd_id.as_str() {
                "insert-frame" => {
                    crate::accessibility_regions::set_tool(state, Tool::Frame);
                    true
                }
                "insert-text" => {
                    crate::accessibility_regions::set_tool(state, Tool::Text);
                    true
                }
                "zoom-to-fit" => {
                    state.viewport.zoom = 1.0;
                    state.viewport.pan_x = 0.0;
                    state.viewport.pan_y = 0.0;
                    true
                }
                "toggle-high-contrast" => {
                    let next = !self.last_high_contrast;
                    let _ = self.set_high_contrast(next, state);
                    true
                }
                "export-png" | "export-pdf" => {
                    state.editor_ui.export_dialog_open = true;
                    true
                }
                _ => false,
            },
        }
    }
}

#[cfg(test)]
mod shell_mode_tests {
    use super::EditorShellMode;

    #[test]
    fn shell_mode_defaults_safely_to_classic_fallback_and_parses_kit_primary() {
        assert_eq!(EditorShellMode::default(), EditorShellMode::ClassicFallback);
        assert!(!EditorShellMode::ClassicFallback.is_kit_primary());
        assert!(EditorShellMode::KitPrimary.is_kit_primary());

        for raw in [
            "kit",
            "kit-primary",
            "KIT_PRIMARY",
            "kitprimary",
            "1",
            "true",
        ] {
            assert_eq!(
                EditorShellMode::parse_config(raw),
                EditorShellMode::KitPrimary,
                "expected KitPrimary for {raw:?}"
            );
        }
        for raw in ["", "classic", "classic-fallback", "0", "false", "unknown"] {
            assert_eq!(
                EditorShellMode::parse_config(raw),
                EditorShellMode::ClassicFallback,
                "expected ClassicFallback for {raw:?}"
            );
        }
    }
}

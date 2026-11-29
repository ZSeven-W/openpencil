//! Representative OpenPencil editor panels and unified [`EditorKitShell`] built
//! on pure-Rust [`jian_ui`] and [`jian_kit`] (Program II, spec §5, Wave 7).
//!
//! Each panel is a self-contained [`jian_ui::Render`] view that consumes
//! [`crate::Theme`], [`crate::Density`], and [`crate::UiPreferences`] through
//! the `to_jian_kit_theme()` / `to_jian_kit_density()` bridges and runs
//! identically on desktop, `wasm32`, mobile, and headless `wgpu` test
//! harnesses without any Skia or platform-specific dependencies.
//!
//! All 14 OpenPencil UI families are represented:
//! 1. [`LayersTreePanel`] — hierarchical layer browser (`VirtualTree`).
//! 2. [`PropertyInspectorPanel`] — node inspector (`Tabs`, `Accordion`, `ScrubInput`, `ColorPicker`, `Select`, `Button`).
//! 3. [`CommandPaletteOverlay`] — modal command launcher (`Dialog`, `Combobox`).
//! 4. [`PreviewDslPanel`] — live embedded `.op` runtime preview (`OpDslView`).
//! 5. [`VariablesKitPanel`] — design tokens & theme axes (`Input`, `Select`, `ColorPicker`, `Button`, `ScrollArea`).
//! 6. [`ExportKitPanel`] — export settings (`Tabs`, `Select`, `ScrubInput`, `Button`).
//! 7. [`AiChatKitPanel`] — AI design assistant (`Markdown`, `ScrollArea`, `Input`, `Button`).
//! 8. [`EditorDockWorkbench`] — docked workspace (`DockArea`, `SplitPane`, `CanvasSurface`, `ToastStack`).
//! 9. [`AgentSettingsKitPanel`] — Agent/MCP/Images/Fonts/Account settings (`Tabs`, `Switch`, `Select`, `Input`, `Badge`, `Button`).
//! 10. [`GitKitPanel`] — Git version control (`Tabs`, `Badge`, `ScrollArea`, `Input`, `Button`).
//! 11. [`MotionTimelineKitPanel`] — Motion animation timeline (`TimelineView`, `Slider`, `Badge`, `Button`).
//! 12. [`SlidesDeckKitPanel`] — Presentation slides deck (`Tabs`, `ScrollArea`, `Badge`, `Button`).
//! 13. [`HomeWorkspaceKitPanel`] — Studio Home & generation workspace (`SegmentedControl`, `Input`, `Progress`, `ScrollArea`).
//! 14. [`AssetCenterKitPanel`] — Assets / Scene Templates / Prompt Center / Design.md (`Tabs`, `Input`, `ScrollArea`, `Markdown`)
//!     plus [`EditorChromeKitBar`] (`Toolbar`, `StatusBar`, `Avatar`) & [`OverlaysModalsKitLayer`] (`DropdownMenu`, `Popover`, `Dialog`, `Sheet`).

pub mod agent_git_panels;
pub mod ai_chat_panel;
pub mod command_palette;
pub mod dock_workbench;
pub mod export_panel;
pub mod home_assets_panels;
pub mod host_mount;
pub mod layers_tree;
pub mod overlays_chrome_panels;
pub mod preview_dsl;
pub mod property_inspector;
pub mod timeline_slides_panels;
pub mod variables_panel;

pub use agent_git_panels::{AgentSettingsKitPanel, GitFileRow, GitKitPanel};
pub use ai_chat_panel::{AiChatEntry, AiChatKitPanel};
pub use command_palette::{CommandEntry, CommandPaletteOverlay};
pub use dock_workbench::EditorDockWorkbench;
pub use export_panel::{ExportFormat, ExportKitPanel, ExportRequestSpec};
pub use home_assets_panels::{AssetCenterKitPanel, HomeWorkspaceKitPanel};
pub use host_mount::{
    EditorKitHostMount, EditorShellMode, KitShellCommandAction, KitShellIntent, KitShellIntentQueue,
};
pub use layers_tree::LayersTreePanel;
pub use overlays_chrome_panels::{EditorChromeKitBar, OverlaysModalsKitLayer};
pub use preview_dsl::{PreviewDslPanel, PREVIEW_DSL_SAMPLE_V1, PREVIEW_DSL_SAMPLE_V2};
pub use property_inspector::{InspectorTab, PropertyInspectorPanel};
pub use timeline_slides_panels::{MotionTimelineKitPanel, SlideDeckEntry, SlidesDeckKitPanel};
pub use variables_panel::{VariableRowEntry, VariablesKitPanel};

use std::cell::RefCell;
use std::rc::Rc;

pub use jian_kit::{PaintBridgeOutput, Theme as KitTheme, ThemeMode as KitThemeMode};
use jian_ui::prelude::*;
pub use jian_ui::{ElementId, Modifiers as KitModifiers, MouseButton as KitMouseButton};
use op_editor_core::{EditorState, ThemeMode, Tool};
use thiserror::Error;

use crate::{Density, Theme, UiPreferences};

/// Structured error type for `op_editor_ui::kit_panels` construction and state updates.
#[derive(Debug, Error)]
pub enum KitPanelError {
    /// Underlying `jian-ui` framework or `.op` runtime error.
    #[error("jian-ui panel error: {0}")]
    Ui(#[from] jian_ui::UiError),
    /// Underlying `jian-kit` component validation error.
    #[error("jian-kit component error: {0}")]
    Kit(#[from] jian_kit::KitError),
    /// A requested command identifier was not found in the palette registry.
    #[error("unknown command palette id: {0}")]
    UnknownCommand(String),
}

/// Convenience result alias for `kit_panels`.
pub type KitPanelResult<T> = Result<T, KitPanelError>;

/// Unified workbench view composing the four Wave 5b panels
/// (`LayersTreePanel`, `PreviewDslPanel`, `PropertyInspectorPanel`, and
/// `CommandPaletteOverlay`) under a shared [`Theme`] and [`UiPreferences`].
pub struct EditorKitWorkbench {
    pub theme: Theme,
    pub preferences: UiPreferences,
    pub layers: Entity<LayersTreePanel>,
    pub inspector: Entity<PropertyInspectorPanel>,
    pub preview: Entity<PreviewDslPanel>,
    pub command_palette: Entity<CommandPaletteOverlay>,
}

impl EditorKitWorkbench {
    /// Build a complete workbench seeded from an [`EditorState`].
    pub fn from_editor(
        state: &EditorState,
        preferences: UiPreferences,
        cx: &mut Context<Self>,
    ) -> KitPanelResult<Self> {
        let theme = Theme::for_mode(
            state.editor_ui.effective_theme_mode(),
            preferences.prefers_high_contrast,
        );
        let kit_theme =
            theme.to_jian_kit_theme(preferences.density, preferences.prefers_high_contrast);
        let layers = cx.new_entity(|ctx| LayersTreePanel::from_editor(state, kit_theme, ctx));
        let inspector =
            cx.new_entity(|ctx| PropertyInspectorPanel::from_editor(state, kit_theme, ctx));
        let op_view = OpDslView::from_source(PREVIEW_DSL_SAMPLE_V1)?;
        let preview = cx.new_entity(|ctx| PreviewDslPanel::from_op_view(op_view, kit_theme, ctx));
        let command_palette =
            cx.new_entity(|ctx| CommandPaletteOverlay::with_default_commands(kit_theme, ctx));
        Ok(Self {
            theme,
            preferences,
            layers,
            inspector,
            preview,
            command_palette,
        })
    }

    /// Resolved [`jian_kit::Theme`] derived from the current [`Theme`] and [`UiPreferences`].
    pub fn kit_theme(&self) -> KitTheme {
        self.theme.to_jian_kit_theme(
            self.preferences.density,
            self.preferences.prefers_high_contrast,
        )
    }

    /// Update density across the workbench and all child panels.
    pub fn set_density(&mut self, density: Density, cx: &mut Context<Self>) {
        self.preferences.density = density;
        self.propagate_theme(cx);
    }

    /// Toggle WCAG AAA high-contrast mode across the workbench and all child panels.
    pub fn set_high_contrast(
        &mut self,
        mode: ThemeMode,
        high_contrast: bool,
        cx: &mut Context<Self>,
    ) {
        self.preferences.prefers_high_contrast = high_contrast;
        self.theme = Theme::for_mode(mode, high_contrast);
        self.propagate_theme(cx);
    }

    fn propagate_theme(&self, cx: &mut Context<Self>) {
        let kit_theme = self.kit_theme();
        cx.defer(move |this, ctx| {
            let layers = this.layers.clone();
            let inspector = this.inspector.clone();
            let preview = this.preview.clone();
            let palette = this.command_palette.clone();
            ctx.update_entity(&layers, |panel, pctx| panel.set_theme(kit_theme, pctx));
            ctx.update_entity(&inspector, |panel, pctx| panel.set_theme(kit_theme, pctx));
            ctx.update_entity(&preview, |panel, pctx| panel.set_theme(kit_theme, pctx));
            ctx.update_entity(&palette, |panel, pctx| panel.set_theme(kit_theme, pctx));
        });
        cx.notify();
    }
}

impl Render for EditorKitWorkbench {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        *window.a11y_preferences_mut() = self.preferences.to_jian_a11y_preferences();
        let kit_theme = self.kit_theme();
        let gap = kit_theme.density.gap();

        v_flex()
            .id("op-kit-workbench")
            .size_full()
            .bg(kit_theme.background)
            .p(gap)
            .gap(gap)
            .child(
                h_flex()
                    .w_full()
                    .flex_1()
                    .gap(gap)
                    .child(div().w(240.0).h_full().child(self.layers.clone()))
                    .child(div().flex_1().h_full().child(self.preview.clone()))
                    .child(div().w(300.0).h_full().child(self.inspector.clone())),
            )
            .child(self.command_palette.clone())
    }
}

/// Active primary workspace surface displayed inside [`EditorKitShell`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KitShellSurface {
    /// Default full docked canvas shell (Layers + Docked Canvas + Inspector).
    #[default]
    DesignCanvas,
    /// Studio Home + Asset Center + Live `.op` Preview view.
    StudioAndAssets,
    /// Variables + Export + AI Chat inspector cluster.
    TokensExportAi,
    /// Agent Settings + Git + Motion Timeline + Slides Deck studio view.
    DevMotionSlides,
}

/// Unified Wave 7 retained shell composing ALL 14 OpenPencil UI families under
/// a single [`Theme`], [`Density`], and [`UiPreferences`] controller.
pub struct EditorKitShell {
    pub theme: Theme,
    pub preferences: UiPreferences,
    pub active_surface: KitShellSurface,
    pub chrome: Entity<EditorChromeKitBar>,
    pub dock: Entity<EditorDockWorkbench>,
    pub layers: Entity<LayersTreePanel>,
    pub inspector: Entity<PropertyInspectorPanel>,
    pub variables: Entity<VariablesKitPanel>,
    pub ai_chat: Entity<AiChatKitPanel>,
    pub export: Entity<ExportKitPanel>,
    pub preview: Entity<PreviewDslPanel>,
    pub command_palette: Entity<CommandPaletteOverlay>,
    pub agent_settings: Entity<AgentSettingsKitPanel>,
    pub git: Entity<GitKitPanel>,
    pub timeline: Entity<MotionTimelineKitPanel>,
    pub slides: Entity<SlidesDeckKitPanel>,
    pub home_workspace: Entity<HomeWorkspaceKitPanel>,
    pub asset_center: Entity<AssetCenterKitPanel>,
    pub overlays: Entity<OverlaysModalsKitLayer>,
    intents: KitShellIntentQueue,
}

impl EditorKitShell {
    /// Construct a unified shell seeded from an [`EditorState`] and [`UiPreferences`].
    pub fn from_editor(
        state: &EditorState,
        preferences: UiPreferences,
        cx: &mut Context<Self>,
    ) -> KitPanelResult<Self> {
        let op_view = OpDslView::from_source(PREVIEW_DSL_SAMPLE_V1)?;
        Ok(Self::from_editor_with_op_view(
            state,
            op_view,
            preferences,
            cx,
        ))
    }

    /// Construct a unified shell with a pre-validated [`OpDslView`].
    pub fn from_editor_with_op_view(
        state: &EditorState,
        op_view: OpDslView,
        preferences: UiPreferences,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::from_editor_with_op_view_and_intents(
            state,
            op_view,
            preferences,
            Rc::new(RefCell::new(Vec::new())),
            cx,
        )
    }

    /// Construct a unified shell with a pre-validated [`OpDslView`] and an
    /// external [`KitShellIntentQueue`] for live host event routing.
    pub fn from_editor_with_op_view_and_intents(
        state: &EditorState,
        op_view: OpDslView,
        preferences: UiPreferences,
        intents: KitShellIntentQueue,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme = Theme::for_mode(
            state.editor_ui.effective_theme_mode(),
            preferences.prefers_high_contrast,
        );
        let kit_theme =
            theme.to_jian_kit_theme(preferences.density, preferences.prefers_high_contrast);
        let chrome_intents = Some(Rc::clone(&intents));
        let chrome = cx.new_entity(|_| {
            EditorChromeKitBar::from_editor_with_intents(state, kit_theme, chrome_intents)
        });
        let dock = cx.new_entity(|ctx| EditorDockWorkbench::from_editor(state, preferences, ctx));
        let layers = cx.new_entity(|ctx| LayersTreePanel::from_editor(state, kit_theme, ctx));
        let inspector =
            cx.new_entity(|ctx| PropertyInspectorPanel::from_editor(state, kit_theme, ctx));
        let variables = cx.new_entity(|ctx| VariablesKitPanel::from_editor(state, kit_theme, ctx));
        let ai_chat = cx.new_entity(|ctx| AiChatKitPanel::from_editor(state, kit_theme, ctx));
        let export = cx.new_entity(|ctx| ExportKitPanel::from_editor(state, kit_theme, ctx));
        let preview = cx.new_entity(|ctx| PreviewDslPanel::from_op_view(op_view, kit_theme, ctx));
        let palette_intents = Some(Rc::clone(&intents));
        let command_palette = cx.new_entity(|ctx| {
            CommandPaletteOverlay::with_default_commands(kit_theme, ctx)
                .with_intents(palette_intents)
        });
        let agent_settings =
            cx.new_entity(|ctx| AgentSettingsKitPanel::from_editor(state, kit_theme, ctx));
        let git = cx.new_entity(|ctx| GitKitPanel::from_editor(state, kit_theme, ctx));
        let timeline =
            cx.new_entity(|ctx| MotionTimelineKitPanel::from_editor(state, kit_theme, ctx));
        let slides = cx.new_entity(|ctx| SlidesDeckKitPanel::from_editor(state, kit_theme, ctx));
        let home_workspace =
            cx.new_entity(|ctx| HomeWorkspaceKitPanel::from_editor(state, kit_theme, ctx));
        let asset_center =
            cx.new_entity(|ctx| AssetCenterKitPanel::from_editor(state, kit_theme, ctx));
        let overlays =
            cx.new_entity(|ctx| OverlaysModalsKitLayer::from_editor(state, kit_theme, ctx));

        Self {
            theme,
            preferences,
            active_surface: KitShellSurface::DesignCanvas,
            chrome,
            dock,
            layers,
            inspector,
            variables,
            ai_chat,
            export,
            preview,
            command_palette,
            agent_settings,
            git,
            timeline,
            slides,
            home_workspace,
            asset_center,
            overlays,
            intents,
        }
    }

    pub fn kit_theme(&self) -> KitTheme {
        self.theme.to_jian_kit_theme(
            self.preferences.density,
            self.preferences.prefers_high_contrast,
        )
    }

    /// Synchronize theme mode and density from live [`EditorState`] into all 14 panels.
    pub fn sync_from_editor(&mut self, state: &EditorState, cx: &mut Context<Self>) {
        let next_density = if state.editor_ui.touch_chrome() {
            Density::Touch
        } else {
            Density::Default
        };
        let next_mode = state.editor_ui.effective_theme_mode();
        let high_contrast = self.preferences.prefers_high_contrast;
        self.preferences.density = next_density;
        self.theme = Theme::for_mode(next_mode, high_contrast);
        let kit_theme = self.kit_theme();
        let zoom_pct = (state.viewport.zoom * 100.0).round().max(1.0) as u32;
        let node_count = state.active_children().len();
        let tool_name = format!("{:?}", state.tool);

        cx.defer(move |this, ctx| {
            let chrome = this.chrome.clone();
            let dock = this.dock.clone();
            let layers = this.layers.clone();
            let inspector = this.inspector.clone();
            let variables = this.variables.clone();
            let ai_chat = this.ai_chat.clone();
            let export = this.export.clone();
            let preview = this.preview.clone();
            let palette = this.command_palette.clone();
            let agent = this.agent_settings.clone();
            let git = this.git.clone();
            let timeline = this.timeline.clone();
            let slides = this.slides.clone();
            let home = this.home_workspace.clone();
            let assets = this.asset_center.clone();
            let overlays = this.overlays.clone();

            ctx.update_entity(&chrome, |c, cctx| {
                c.zoom_percent = zoom_pct;
                c.node_count = node_count;
                c.active_tool = tool_name;
                c.set_theme(kit_theme, cctx);
            });
            ctx.update_entity(&dock, |d, dctx| {
                d.set_density(next_density, dctx);
                d.set_theme_mode(next_mode, high_contrast, dctx);
            });
            ctx.update_entity(&layers, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&inspector, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&variables, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&ai_chat, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&export, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&preview, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&palette, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&agent, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&git, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&timeline, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&slides, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&home, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&assets, |p, pctx| p.set_theme(kit_theme, pctx));
            ctx.update_entity(&overlays, |p, pctx| p.set_theme(kit_theme, pctx));
        });
        cx.notify();
    }

    pub fn set_surface(&mut self, surface: KitShellSurface, cx: &mut Context<Self>) {
        self.active_surface = surface;
        cx.notify();
    }
}

impl Render for EditorKitShell {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        *window.a11y_preferences_mut() = self.preferences.to_jian_a11y_preferences();
        let kit_theme = self.kit_theme();
        let gap = kit_theme.density.gap();

        let body = match self.active_surface {
            KitShellSurface::DesignCanvas => h_flex()
                .w_full()
                .flex_1()
                .gap(gap)
                .child(div().w(240.0).h_full().child(self.layers.clone()))
                .child(div().flex_1().h_full().child(self.dock.clone()))
                .child(div().w(300.0).h_full().child(self.inspector.clone())),
            KitShellSurface::StudioAndAssets => h_flex()
                .w_full()
                .flex_1()
                .gap(gap)
                .child(div().w(360.0).h_full().child(self.home_workspace.clone()))
                .child(div().flex_1().h_full().child(self.preview.clone()))
                .child(div().w(340.0).h_full().child(self.asset_center.clone())),
            KitShellSurface::TokensExportAi => h_flex()
                .w_full()
                .flex_1()
                .gap(gap)
                .child(div().w(340.0).h_full().child(self.variables.clone()))
                .child(div().flex_1().h_full().child(self.ai_chat.clone()))
                .child(div().w(320.0).h_full().child(self.export.clone())),
            KitShellSurface::DevMotionSlides => v_flex()
                .w_full()
                .flex_1()
                .gap(gap)
                .child(
                    h_flex()
                        .w_full()
                        .flex_1()
                        .gap(gap)
                        .child(div().w(320.0).h_full().child(self.agent_settings.clone()))
                        .child(div().flex_1().h_full().child(self.git.clone()))
                        .child(div().w(280.0).h_full().child(self.slides.clone())),
                )
                .child(div().w_full().h(220.0).child(self.timeline.clone())),
        };

        let key_intents = Rc::clone(&self.intents);
        let key_palette = self.command_palette.clone();
        let action_intents = Rc::clone(&self.intents);
        let scroll_intents = Rc::clone(&self.intents);

        v_flex()
            .id("op-kit-shell")
            .size_full()
            .bg(kit_theme.background)
            .p(gap)
            .gap(gap)
            .on_scroll_wheel(move |ev, _window, _app| {
                let intent = if ev
                    .modifiers
                    .intersects(KitModifiers::CONTROL | KitModifiers::META)
                {
                    KitShellIntent::ZoomDelta(ev.delta_y)
                } else {
                    KitShellIntent::PanDelta(ev.delta_x, ev.delta_y)
                };
                scroll_intents.borrow_mut().push(intent);
                true
            })
            .on_key_down(move |ev, _window, app| {
                let primary = ev
                    .keystroke
                    .modifiers
                    .intersects(KitModifiers::CONTROL | KitModifiers::META);
                let key = ev.keystroke.key.as_str();
                if primary && key == "k" {
                    let is_open = key_palette.read(app).open;
                    key_intents
                        .borrow_mut()
                        .push(KitShellIntent::SetCommandPaletteOpen(!is_open));
                    return true;
                }
                if key_palette.read(app).open {
                    match key {
                        "escape" => {
                            key_intents
                                .borrow_mut()
                                .push(KitShellIntent::SetCommandPaletteOpen(false));
                            return true;
                        }
                        "enter" => {
                            let _ = key_palette.update(app, |p, pctx| p.execute_selected(pctx));
                            return true;
                        }
                        _ => {}
                    }
                }
                if ev.keystroke.modifiers.is_empty() {
                    let tool = match key {
                        "v" => Some(Tool::Select),
                        "f" => Some(Tool::Frame),
                        "t" => Some(Tool::Text),
                        "r" => Some(Tool::Rect),
                        "h" => Some(Tool::Hand),
                        _ => None,
                    };
                    if let Some(tool) = tool {
                        key_intents.borrow_mut().push(KitShellIntent::SetTool(tool));
                        return true;
                    }
                }
                false
            })
            .on_action::<KitShellCommandAction>(move |act, _window, _app| {
                action_intents.borrow_mut().push(act.0.clone());
                true
            })
            .child(self.chrome.clone())
            .child(body)
            .child(self.command_palette.clone())
            .child(self.overlays.clone())
    }
}

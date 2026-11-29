//! OpenPencil Docked Workbench built on
//! [`jian_kit::{DockArea, SplitPane, CanvasSurface, ToastStack}`].

use jian_kit::prelude::{
    CanvasSurface, CanvasSurfaceState, DockArea, DockAreaState, DockGroup, DockPanel, SplitAxis,
    SplitPane, SplitPaneState, Theme as KitTheme, ToastKind, ToastStack, ToastStackState,
};
use jian_ui::accesskit::Role;
use jian_ui::prelude::*;
use jian_ui::Painter;
use op_editor_core::{EditorState, ThemeMode};

use super::KitPanelResult;
use crate::{Density, Theme, UiPreferences};

/// Full docked editor workbench composing `DockArea`, `SplitPane`,
/// `CanvasSurface`, and `ToastStack` under a shared [`Theme`] and
/// [`UiPreferences`].
pub struct EditorDockWorkbench {
    pub theme: Theme,
    pub preferences: UiPreferences,
    pub outer_split: Entity<SplitPaneState>,
    pub inner_split: Entity<SplitPaneState>,
    pub left_dock: Entity<DockAreaState>,
    pub right_dock: Entity<DockAreaState>,
    pub canvas: Entity<CanvasSurfaceState>,
    pub toasts: Entity<ToastStackState>,
    pub document_title: String,
}

impl EditorDockWorkbench {
    /// Build a docked workbench seeded from an [`EditorState`] and [`UiPreferences`].
    pub fn from_editor(
        state: &EditorState,
        preferences: UiPreferences,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme = Theme::for_mode(
            state.editor_ui.effective_theme_mode(),
            preferences.prefers_high_contrast,
        );
        let kit_density = preferences.density.to_jian_kit_density();
        let node_count = state.active_children().len();
        let var_count = state.doc.variables.as_ref().map_or(0, |m| m.len());
        let document_title = state
            .doc
            .pages
            .as_ref()
            .and_then(|pages| pages.get(state.ui.active_page_index))
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Untitled Document".to_owned());

        let left_dock = cx.new_entity(|_| {
            DockAreaState::new(vec![DockGroup::new(
                "left-rail",
                vec![
                    DockPanel::new(
                        "layers",
                        "Layers",
                        format!("{node_count} top-level nodes on active page"),
                    ),
                    DockPanel::new(
                        "variables",
                        "Variables",
                        format!("{var_count} design tokens bound to themes"),
                    ),
                ],
            )])
        });
        let right_dock = cx.new_entity(|_| {
            DockAreaState::new(vec![DockGroup::new(
                "right-rail",
                vec![
                    DockPanel::new(
                        "inspector",
                        "Inspector",
                        "Geometry, fills, typography, and effects",
                    ),
                    DockPanel::new(
                        "export",
                        "Export",
                        "PNG / WebP / SVG / Vector PDF output presets",
                    ),
                    DockPanel::new(
                        "ai-chat",
                        "AI Chat",
                        "Markdown-powered multi-turn design copilot",
                    ),
                ],
            )])
        });
        let outer_split = cx.new_entity(|_| {
            SplitPaneState::new(SplitAxis::Horizontal, 240.0, 180.0, 420.0).with_max_first(420.0)
        });
        let inner_split = cx.new_entity(|_| {
            SplitPaneState::new(SplitAxis::Horizontal, 620.0, 260.0, 220.0).with_max_first(1200.0)
        });
        let canvas = cx.new_entity(|_| CanvasSurfaceState::new(kit_density));
        let toasts = cx.new_entity(|_| ToastStackState::new());

        Self {
            theme,
            preferences,
            outer_split,
            inner_split,
            left_dock,
            right_dock,
            canvas,
            toasts,
            document_title,
        }
    }

    pub fn kit_theme(&self) -> KitTheme {
        self.theme.to_jian_kit_theme(
            self.preferences.density,
            self.preferences.prefers_high_contrast,
        )
    }

    /// Update density across workbench theme and canvas selection handle sizing.
    pub fn set_density(&mut self, density: Density, cx: &mut Context<Self>) {
        self.preferences.density = density;
        let kit_density = density.to_jian_kit_density();
        let canvas = self.canvas.clone();
        cx.defer(move |_, ctx| {
            ctx.update_entity(&canvas, |st, cctx| {
                st.density = kit_density;
                cctx.notify();
            });
        });
        cx.notify();
    }

    /// Switch theme mode and high-contrast preference.
    pub fn set_theme_mode(&mut self, mode: ThemeMode, high_contrast: bool, cx: &mut Context<Self>) {
        self.preferences.prefers_high_contrast = high_contrast;
        self.theme = Theme::for_mode(mode, high_contrast);
        cx.notify();
    }

    /// Push a notification toast (drained into `LiveAnnounceQueue` on render).
    pub fn push_toast(
        &mut self,
        title: impl Into<String>,
        kind: ToastKind,
        cx: &mut Context<Self>,
    ) -> u64 {
        let title = title.into();
        let toasts = self.toasts.clone();
        let id = cx.update_entity(&toasts, |stack, sctx| {
            let id = stack.push(title, kind);
            sctx.notify();
            id
        });
        cx.notify();
        id
    }

    /// Activate a docked panel inside the left or right dock area.
    pub fn activate_dock_panel(
        &mut self,
        right_side: bool,
        group_id: &str,
        panel_index: usize,
        cx: &mut Context<Self>,
    ) -> KitPanelResult<()> {
        let dock = if right_side {
            self.right_dock.clone()
        } else {
            self.left_dock.clone()
        };
        let res = cx.update_entity(&dock, |st, dctx| {
            let r = st.activate(group_id, panel_index);
            dctx.notify();
            r
        });
        res?;
        cx.notify();
        Ok(())
    }
}

impl Render for EditorDockWorkbench {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        *window.a11y_preferences_mut() = self.preferences.to_jian_a11y_preferences();
        let kit_theme = self.kit_theme();
        let accent = kit_theme.accent;
        let surface = kit_theme.surface_elevated;
        let border = kit_theme.border_strong;

        let canvas = CanvasSurface::new(
            "op-kit-dock-canvas",
            self.canvas.clone(),
            move |painter: &mut dyn Painter, bounds: Rect, cs: &CanvasSurfaceState| {
                let artboard = Rect::xywh(
                    bounds.origin.x + 48.0 + cs.pan.x,
                    bounds.origin.y + 40.0 + cs.pan.y,
                    320.0 * cs.zoom,
                    220.0 * cs.zoom,
                );
                painter.fill_round_rect(artboard, 10.0, surface);
                painter.stroke_rect(artboard, border, 1.5);

                let handle_r = cs.handle_hit_radius().min(14.0);
                let handle = Rect::xywh(
                    artboard.origin.x + artboard.size.x - handle_r * 0.5,
                    artboard.origin.y + artboard.size.y - handle_r * 0.5,
                    handle_r,
                    handle_r,
                );
                painter.fill_round_rect(handle, handle_r * 0.5, accent);
            },
        )
        .theme(kit_theme);

        let left_area = DockArea::new("op-kit-dock-left", self.left_dock.clone()).theme(kit_theme);
        let right_area =
            DockArea::new("op-kit-dock-right", self.right_dock.clone()).theme(kit_theme);

        let center_and_right = SplitPane::new(
            "op-kit-dock-inner-split",
            self.inner_split.clone(),
            canvas,
            right_area,
        )
        .theme(kit_theme);

        let full_split = SplitPane::new(
            "op-kit-dock-outer-split",
            self.outer_split.clone(),
            left_area,
            center_and_right,
        )
        .theme(kit_theme);

        v_flex()
            .id("op-kit-dock-workbench")
            .size_full()
            .bg(kit_theme.background)
            .p(kit_theme.density.gap())
            .gap(kit_theme.density.gap())
            .a11y_role(Role::Region)
            .a11y_label(format!("OpenPencil Workbench — {}", self.document_title))
            .child(div().w_full().flex_1().child(full_split))
            .child(ToastStack::new(self.toasts.clone()).theme(kit_theme))
    }
}

//! OpenPencil Editor Chrome (`Toolbar` + `StatusBar`) and Overlays/Modals
//! (`DropdownMenu`, `Popover`, `Dialog`, `Sheet`, `Avatar`, `Badge`, `Progress`)
//! plus shared `paint_bridge` helpers used by `op-editor-ui/src/widgets/*`.

use jian_kit::prelude::*;
use jian_ui::accesskit::Role;
use jian_ui::prelude::*;
use op_editor_core::{EditorState, Tool};

use super::host_mount::{KitShellIntent, KitShellIntentQueue};
use crate::{Density, Theme as OpTheme};

/// Shared `jian_kit::paint_bridge::paint_element_into` helper that paints a
/// themed rounded surface card (background + border) into an active painter.
pub(crate) fn paint_kit_surface(
    backend: &mut dyn crate::RenderBackend,
    theme: &OpTheme,
    rect: Rect,
    radius: f32,
    fill: Color,
    border: Color,
) {
    let kit_theme = theme.to_jian_kit_theme(Density::Default, false);
    let card = div()
        .size_full()
        .bg(fill)
        .border_1()
        .border_color(border)
        .rounded(radius);
    let _ = paint_element_into(backend, rect, &kit_theme, card);
}

/// Shared `jian_kit::Separator` painter for hairline horizontal/vertical dividers.
pub(crate) fn paint_kit_separator(
    backend: &mut dyn crate::RenderBackend,
    theme: &OpTheme,
    rect: Rect,
    vertical: bool,
) {
    let kit_theme = theme.to_jian_kit_theme(Density::Default, false);
    let sep = if vertical {
        Separator::vertical("op-widget-sep-v")
            .length(rect.size.y.max(1.0))
            .theme(kit_theme)
    } else {
        Separator::horizontal("op-widget-sep-h")
            .length(rect.size.x.max(1.0))
            .theme(kit_theme)
    };
    let _ = paint_element_into(backend, rect, &kit_theme, sep);
}

/// Shared `jian_kit::Progress` painter for modal progress bars.
pub(crate) fn paint_kit_progress(
    backend: &mut dyn crate::RenderBackend,
    theme: &OpTheme,
    rect: Rect,
    value: Option<f32>,
    label: &str,
) {
    let kit_theme = theme.to_jian_kit_theme(Density::Default, false);
    let bar = match value {
        Some(v) => Progress::new("op-widget-progress", v),
        None => Progress::indeterminate("op-widget-progress"),
    }
    .label(label)
    .width(rect.size.x.max(24.0))
    .height(rect.size.y.max(4.0))
    .theme(kit_theme);
    let _ = paint_element_into(backend, rect, &kit_theme, bar);
}

/// Top Toolbar + Bottom StatusBar chrome built on `jian-kit` `Toolbar`,
/// `StatusBar`, `Button`, `Badge`, `Avatar`, and `Separator`.
pub struct EditorChromeKitBar {
    pub theme: Theme,
    pub active_tool: String,
    pub zoom_percent: u32,
    pub node_count: usize,
    pub user_initials: String,
    intents: Option<KitShellIntentQueue>,
}

impl EditorChromeKitBar {
    pub fn from_editor(state: &EditorState, theme: Theme, _cx: &mut Context<Self>) -> Self {
        Self::from_editor_with_intents(state, theme, None)
    }

    pub fn from_editor_with_intents(
        state: &EditorState,
        theme: Theme,
        intents: Option<KitShellIntentQueue>,
    ) -> Self {
        let user_initials = match &state.editor_ui.account {
            op_editor_core::AccountState::SignedIn { display_name, .. } => display_name
                .split_whitespace()
                .filter_map(|w| w.chars().next())
                .take(2)
                .collect::<String>()
                .to_uppercase(),
            op_editor_core::AccountState::Anonymous => "OP".to_owned(),
        };
        Self {
            theme,
            active_tool: format!("{:?}", state.tool),
            zoom_percent: (state.viewport.zoom * 100.0).round().max(1.0) as u32,
            node_count: state.active_children().len(),
            user_initials,
            intents,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }
}

impl Render for EditorChromeKitBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let density_label = match theme.density {
            jian_kit::Density::Compact => "Compact",
            jian_kit::Density::Default => "Default",
            jian_kit::Density::Touch => "Touch",
        };
        let make_tool_button = |id: &'static str, label: &'static str, tool: Tool| {
            let active = self.active_tool == format!("{tool:?}");
            let mut btn = Button::new(id, label).size(ButtonSize::Sm).theme(theme);
            btn = if active { btn.primary() } else { btn.ghost() };
            let entity = cx.entity();
            let intents = self.intents.clone();
            btn.on_click(move |_window, app| {
                entity.update(app, |bar, bctx| {
                    bar.active_tool = format!("{tool:?}");
                    bctx.notify();
                });
                if let Some(queue) = &intents {
                    queue.borrow_mut().push(KitShellIntent::SetTool(tool));
                }
            })
        };
        let toolbar = Toolbar::new("op-kit-editor-toolbar", "OpenPencil Main Toolbar")
            .theme(theme)
            .child(make_tool_button(
                "op-kit-tool-select",
                "Select",
                Tool::Select,
            ))
            .child(make_tool_button("op-kit-tool-frame", "Frame", Tool::Frame))
            .child(make_tool_button("op-kit-tool-text", "Text", Tool::Text))
            .child(Separator::vertical("op-kit-toolbar-sep").theme(theme))
            .child(
                Badge::new("op-kit-active-tool-badge", self.active_tool.clone())
                    .variant(BadgeVariant::Accent)
                    .theme(theme),
            )
            .child(
                Avatar::new(
                    "op-kit-account-avatar",
                    self.user_initials.clone(),
                    "Account",
                )
                .size(26.0)
                .theme(theme),
            );

        let status_bar = StatusBar::new("op-kit-editor-statusbar")
            .label("Editor Status Bar")
            .theme(theme)
            .left(
                Badge::new("op-kit-status-nodes", format!("{} layers", self.node_count))
                    .variant(BadgeVariant::Default)
                    .theme(theme),
            )
            .left(
                Badge::new("op-kit-status-density", density_label)
                    .variant(BadgeVariant::Outline)
                    .theme(theme),
            )
            .right(
                Badge::new("op-kit-status-zoom", format!("{}%", self.zoom_percent))
                    .variant(BadgeVariant::Accent)
                    .theme(theme),
            );

        v_flex()
            .id("op-kit-chrome-bar")
            .w_full()
            .gap(4.0)
            .a11y_role(Role::Region)
            .a11y_label("Editor Chrome")
            .child(toolbar)
            .child(status_bar)
    }
}

/// Overlay, Menu, Popover, Modal, and Mobile Sheet layer built on `jian-kit`
/// `DropdownMenu`, `Popover`, `Dialog`, `Sheet`, `Avatar`, `Badge`, `Input`,
/// `Button`, and `Progress`.
pub struct OverlaysModalsKitLayer {
    pub theme: Theme,
    pub file_menu: Entity<MenuState>,
    pub collab_open: bool,
    pub import_modal_open: bool,
    pub mobile_sheet_open: bool,
    pub import_focus: FocusHandle,
    pub collab_join_input: Entity<InputState>,
    pub last_menu_action: Option<String>,
}

impl OverlaysModalsKitLayer {
    pub fn from_editor(_state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let file_menu = cx.new_entity(|_| {
            MenuState::new(vec![
                MenuItem::action("new-file", "New File").with_shortcut("Cmd+N"),
                MenuItem::action("open-file", "Open...").with_shortcut("Cmd+O"),
                MenuItem::Separator,
                MenuItem::action("export-image", "Export Image...").with_shortcut("Cmd+Shift+P"),
                MenuItem::action("import-figma", "Import Figma / HTML..."),
            ])
        });
        let collab_join_input = cx
            .new_entity(|_| InputState::new("").with_placeholder("Paste collaboration invite..."));
        Self {
            theme,
            file_menu,
            collab_open: false,
            import_modal_open: false,
            mobile_sheet_open: false,
            import_focus: FocusHandle::new(),
            collab_join_input,
            last_menu_action: None,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn open_file_menu(&mut self, anchor: Point2D, cx: &mut Context<Self>) {
        let menu = self.file_menu.clone();
        cx.update_entity(&menu, |st, mctx| {
            st.open_at(anchor);
            mctx.notify();
        });
        cx.notify();
    }
}

impl Render for OverlaysModalsKitLayer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let this_menu = cx.entity();
        let this_collab = cx.entity();
        let this_modal = cx.entity();
        let this_sheet = cx.entity();

        let dropdown = DropdownMenu::new("op-kit-file-menu", self.file_menu.clone())
            .width(230.0)
            .theme(theme)
            .on_select(move |action_id, _, app| {
                let id = action_id.to_owned();
                this_menu.update(app, |layer, lctx| {
                    layer.last_menu_action = Some(id);
                    lctx.notify();
                });
            });

        let collab_popover = Popover::new(
            "op-kit-collab-popover",
            self.collab_open,
            Rect::xywh(640.0, 54.0, 320.0, 190.0),
            v_flex()
                .w_full()
                .gap(8.0)
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            h_flex()
                                .gap(6.0)
                                .items_center()
                                .child(
                                    Avatar::new("op-kit-collab-avatar", "OP", "Host")
                                        .size(24.0)
                                        .theme(theme),
                                )
                                .child(
                                    text("Live Collaboration")
                                        .color(theme.text_primary)
                                        .size(theme.density.font_size())
                                        .weight(600),
                                ),
                        )
                        .child(
                            Badge::new("op-kit-collab-badge", "Ready")
                                .variant(BadgeVariant::Success)
                                .theme(theme),
                        ),
                )
                .child(
                    Input::new("op-kit-collab-input", self.collab_join_input.clone())
                        .label("Session")
                        .theme(theme),
                )
                .child(
                    Button::new("op-kit-collab-join", "Join Session")
                        .primary()
                        .size(ButtonSize::Sm)
                        .theme(theme),
                ),
        )
        .theme(theme)
        .on_dismiss(move |_, app| {
            this_collab.update(app, |layer, lctx| {
                layer.collab_open = false;
                lctx.notify();
            });
        });

        let import_dialog = Dialog::new(
            "op-kit-import-dialog",
            self.import_modal_open,
            "Import Figma / HTML",
        )
        .size(440.0, 210.0)
        .focus_handle(&self.import_focus)
        .theme(theme)
        .body(
            v_flex()
                .w_full()
                .gap(8.0)
                .child(
                    text("Drop a .fig or .html/.zip archive to import into OpenPencil.")
                        .color(theme.text_secondary)
                        .size(theme.density.font_size()),
                )
                .child(
                    Progress::new("op-kit-import-progress", 0.5)
                        .label("Import Progress")
                        .width(360.0)
                        .theme(theme),
                ),
        )
        .footer(
            Button::new("op-kit-import-close", "Close")
                .outline()
                .theme(theme)
                .on_click(move |_, app| {
                    this_modal.update(app, |layer, lctx| {
                        layer.import_modal_open = false;
                        lctx.notify();
                    });
                }),
        );

        let mobile_sheet = Sheet::new(
            "op-kit-mobile-more-sheet",
            self.mobile_sheet_open,
            "More Actions",
        )
        .side(SheetSide::Bottom)
        .extent(220.0)
        .theme(theme)
        .content(
            h_flex()
                .w_full()
                .gap(8.0)
                .child(
                    Button::new("op-kit-sheet-export", "Export")
                        .primary()
                        .theme(theme),
                )
                .child(
                    Button::new("op-kit-sheet-vars", "Variables")
                        .secondary()
                        .theme(theme),
                )
                .child(
                    Button::new("op-kit-sheet-settings", "Settings")
                        .outline()
                        .theme(theme),
                ),
        )
        .on_dismiss(move |_, app| {
            this_sheet.update(app, |layer, lctx| {
                layer.mobile_sheet_open = false;
                lctx.notify();
            });
        });

        div()
            .id("op-kit-overlays-layer")
            .child(dropdown)
            .child(collab_popover)
            .child(import_dialog)
            .child(mobile_sheet)
    }
}

//! OpenPencil Agent Settings and Git panels built on
//! [`jian_kit::{Tabs, Switch, Select, Input, Badge, Button, ScrollArea, Separator}`].

use jian_kit::prelude::*;
use jian_ui::accesskit::Role;
use jian_ui::prelude::*;
use op_editor_core::EditorState;

/// Agent Settings panel covering Agents, MCP, Images, Fonts, and Account tabs.
pub struct AgentSettingsKitPanel {
    pub theme: Theme,
    pub tabs: Entity<TabsState>,
    pub provider_select: Entity<SelectState>,
    pub endpoint_input: Entity<InputState>,
    pub mcp_enabled: bool,
    pub mcp_switch_focus: FocusHandle,
    pub auto_connect: bool,
    pub auto_switch_focus: FocusHandle,
    pub save_clicks: usize,
}

impl AgentSettingsKitPanel {
    /// Construct an Agent Settings panel seeded from `state.editor_ui.agent_settings`.
    pub fn from_editor(state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let tabs = cx.new_entity(|_| {
            TabsState::new(vec![
                TabItem::new("agents", "Agents"),
                TabItem::new("mcp", "MCP"),
                TabItem::new("images", "Images"),
                TabItem::new("fonts", "Fonts"),
                TabItem::new("account", "Account"),
            ])
        });
        let provider_select = cx.new_entity(|_| {
            let mut st = SelectState::new(vec![
                SelectOption::new("claude", "Claude Code"),
                SelectOption::new("openai", "OpenAI Codex"),
                SelectOption::new("gemini", "Gemini CLI"),
                SelectOption::new("custom", "OpenAI-Compatible"),
            ]);
            let _ = st.select_index(0);
            st
        });
        let endpoint_input = cx.new_entity(|_| {
            InputState::new("https://api.anthropic.com").with_placeholder("Provider endpoint URL")
        });
        let mcp_enabled = state.editor_ui.agent_settings.mcp_server.running;
        Self {
            theme,
            tabs,
            provider_select,
            endpoint_input,
            mcp_enabled,
            mcp_switch_focus: FocusHandle::new(),
            auto_connect: true,
            auto_switch_focus: FocusHandle::new(),
            save_clicks: 0,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }
}

impl Render for AgentSettingsKitPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let this_mcp = cx.entity();
        let this_auto = cx.entity();
        let this_save = cx.entity();
        let status_label = if self.mcp_enabled {
            "MCP Live"
        } else {
            "MCP Idle"
        };
        let status_variant = if self.mcp_enabled {
            BadgeVariant::Success
        } else {
            BadgeVariant::Outline
        };

        v_flex()
            .id("op-kit-agent-settings-panel")
            .size_full()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .p(pad)
            .gap(gap)
            .a11y_role(Role::Region)
            .a11y_label("Agent Settings Panel")
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        text("Agent Settings")
                            .color(theme.text_primary)
                            .size(theme.density.font_size() + 1.0)
                            .weight(600),
                    )
                    .child(
                        Badge::new("op-kit-agent-mcp-badge", status_label)
                            .variant(status_variant)
                            .theme(theme),
                    ),
            )
            .child(Tabs::new("op-kit-agent-tabs", self.tabs.clone()).theme(theme))
            .child(Separator::horizontal("op-kit-agent-sep").theme(theme))
            .child(
                Select::new("op-kit-agent-provider", self.provider_select.clone())
                    .placeholder("Provider")
                    .theme(theme),
            )
            .child(
                Input::new("op-kit-agent-endpoint", self.endpoint_input.clone())
                    .label("Endpoint")
                    .theme(theme),
            )
            .child(
                Switch::new(
                    "op-kit-agent-mcp-switch",
                    "Run local MCP server",
                    self.mcp_enabled,
                )
                .focus_handle(&self.mcp_switch_focus)
                .theme(theme)
                .on_change(move |checked, _, app| {
                    this_mcp.update(app, |panel, pctx| {
                        panel.mcp_enabled = checked;
                        pctx.notify();
                    });
                }),
            )
            .child(
                Switch::new(
                    "op-kit-agent-auto-switch",
                    "Auto-connect workspace agents",
                    self.auto_connect,
                )
                .focus_handle(&self.auto_switch_focus)
                .theme(theme)
                .on_change(move |checked, _, app| {
                    this_auto.update(app, |panel, pctx| {
                        panel.auto_connect = checked;
                        pctx.notify();
                    });
                }),
            )
            .child(
                h_flex().w_full().justify_end().child(
                    Button::new("op-kit-agent-save", "Save Settings")
                        .primary()
                        .theme(theme)
                        .on_click(move |_, app| {
                            this_save.update(app, |panel, pctx| {
                                panel.save_clicks += 1;
                                pctx.notify();
                            });
                        }),
                ),
            )
    }
}

/// One changed file entry shown inside [`GitKitPanel`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitFileRow {
    pub path: String,
    pub status: String,
}

/// Git version-control panel built on `jian-kit` `Tabs`, `Badge`, `ScrollArea`,
/// `Input`, `Button`, and `Separator`.
pub struct GitKitPanel {
    pub theme: Theme,
    pub branch: String,
    pub tabs: Entity<TabsState>,
    pub files: Vec<GitFileRow>,
    pub scroll: Entity<ScrollAreaState>,
    pub commit_message: Entity<InputState>,
    pub commits_created: Vec<String>,
}

impl GitKitPanel {
    /// Construct a Git panel seeded from `state.editor_ui.git_panel`.
    pub fn from_editor(state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let branch = state
            .editor_ui
            .git_panel
            .branch
            .clone()
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| "main".to_owned());
        let files = vec![
            GitFileRow {
                path: "design/home.op".to_owned(),
                status: "M".to_owned(),
            },
            GitFileRow {
                path: "tokens/theme.op".to_owned(),
                status: "A".to_owned(),
            },
        ];
        let tabs = cx.new_entity(|_| {
            TabsState::new(vec![
                TabItem::new("changes", "Changes"),
                TabItem::new("branches", "Branches"),
                TabItem::new("history", "History"),
            ])
        });
        let scroll = cx.new_entity(|_| {
            ScrollAreaState::new(Point2D::new(300.0, 120.0), Point2D::new(300.0, 100.0))
        });
        let commit_message = cx.new_entity(|_| {
            InputState::new("").with_placeholder("Commit message for .op changes...")
        });
        Self {
            theme,
            branch,
            tabs,
            files,
            scroll,
            commit_message,
            commits_created: Vec::new(),
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn commit(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let msg = self.commit_message.read(cx.app()).value().trim().to_owned();
        if msg.is_empty() {
            return None;
        }
        self.commits_created.push(msg.clone());
        let input = self.commit_message.clone();
        cx.defer(move |_, ctx| {
            ctx.update_entity(&input, |st, ictx| {
                st.set_value("");
                ictx.notify();
            });
        });
        cx.notify();
        Some(msg)
    }
}

impl Render for GitKitPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let this_commit = cx.entity();

        let mut list = v_flex().w_full().gap(4.0);
        for (idx, file) in self.files.iter().enumerate() {
            list = list.child(
                h_flex()
                    .id(("op-kit-git-file", idx))
                    .w_full()
                    .h(28.0)
                    .px(8.0)
                    .items_center()
                    .justify_between()
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius_sm)
                    .child(
                        text(file.path.clone())
                            .color(theme.text_primary)
                            .size(theme.density.font_size() - 1.0),
                    )
                    .child(
                        Badge::new(("op-kit-git-status", idx), file.status.clone())
                            .variant(BadgeVariant::Accent)
                            .theme(theme),
                    ),
            );
        }

        v_flex()
            .id("op-kit-git-panel")
            .size_full()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .p(pad)
            .gap(gap)
            .a11y_role(Role::Region)
            .a11y_label("Git Panel")
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        text("Git")
                            .color(theme.text_primary)
                            .size(theme.density.font_size() + 1.0)
                            .weight(600),
                    )
                    .child(
                        Badge::new("op-kit-git-branch", self.branch.clone())
                            .variant(BadgeVariant::Default)
                            .theme(theme),
                    ),
            )
            .child(Tabs::new("op-kit-git-tabs", self.tabs.clone()).theme(theme))
            .child(Separator::horizontal("op-kit-git-sep").theme(theme))
            .child(ScrollArea::new("op-kit-git-scroll", self.scroll.clone(), list).theme(theme))
            .child(
                Input::new("op-kit-git-message", self.commit_message.clone())
                    .label("Commit")
                    .theme(theme),
            )
            .child(
                h_flex().w_full().justify_end().child(
                    Button::new("op-kit-git-commit", "Commit")
                        .primary()
                        .theme(theme)
                        .on_click(move |_, app| {
                            this_commit.update(app, |panel, pctx| {
                                let _ = panel.commit(pctx);
                            });
                        }),
                ),
            )
    }
}

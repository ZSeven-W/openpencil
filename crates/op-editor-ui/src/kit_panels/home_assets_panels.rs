//! OpenPencil Studio Home / Workspace and Asset / Template / Prompt / Design.md
//! panels built on
//! [`jian_kit::{SegmentedControl, Input, Button, Progress, ScrollArea, Tabs, Markdown, Badge, Separator}`].

use jian_kit::prelude::*;
use jian_ui::accesskit::Role;
use jian_ui::prelude::*;
use op_editor_core::EditorState;

/// Studio Home & Generation Workspace panel built on `jian-kit`
/// `SegmentedControl`, `Input`, `Button`, `Progress`, `ScrollArea`, and `Badge`.
pub struct HomeWorkspaceKitPanel {
    pub theme: Theme,
    pub selected_family: usize,
    pub prompt: Entity<InputState>,
    pub scroll: Entity<ScrollAreaState>,
    pub generation_progress: f32,
    pub recent_works: Vec<String>,
    pub generate_clicks: usize,
}

impl HomeWorkspaceKitPanel {
    pub fn from_editor(_state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let prompt = cx.new_entity(|_| {
            InputState::new("").with_placeholder("Describe a screen, deck, or interactive app...")
        });
        let recent_works = vec![
            "SaaS Analytics Dashboard".to_owned(),
            "Q4 Product Keynote Deck".to_owned(),
            "Mobile Fintech Wallet".to_owned(),
        ];
        let scroll = cx.new_entity(|_| {
            ScrollAreaState::new(Point2D::new(360.0, 140.0), Point2D::new(360.0, 120.0))
        });
        Self {
            theme,
            selected_family: 0,
            prompt,
            scroll,
            generation_progress: 0.65,
            recent_works,
            generate_clicks: 0,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }
}

impl Render for HomeWorkspaceKitPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let this_seg = cx.entity();
        let this_gen = cx.entity();

        let mut works_list = v_flex().w_full().gap(6.0);
        for (idx, work) in self.recent_works.iter().enumerate() {
            works_list = works_list.child(
                h_flex()
                    .id(("op-kit-home-work", idx))
                    .w_full()
                    .h(32.0)
                    .px(10.0)
                    .items_center()
                    .justify_between()
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius_sm)
                    .child(
                        text(work.clone())
                            .color(theme.text_primary)
                            .size(theme.density.font_size() - 1.0),
                    )
                    .child(
                        Badge::new(("op-kit-home-work-badge", idx), ".op")
                            .variant(BadgeVariant::Outline)
                            .theme(theme),
                    ),
            );
        }

        v_flex()
            .id("op-kit-home-workspace-panel")
            .size_full()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .p(pad)
            .gap(gap)
            .a11y_role(Role::Region)
            .a11y_label("Studio Home & Workspace Panel")
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        text("Studio Home")
                            .color(theme.text_primary)
                            .size(theme.density.font_size() + 2.0)
                            .weight(700),
                    )
                    .child(
                        Badge::new("op-kit-home-badge", "Workspace")
                            .variant(BadgeVariant::Accent)
                            .theme(theme),
                    ),
            )
            .child(
                SegmentedControl::new(
                    "op-kit-home-mode",
                    "Workspace Family",
                    vec![
                        SegmentItem::new("design", "Design"),
                        SegmentItem::new("deck", "Deck"),
                        SegmentItem::new("app", "App"),
                        SegmentItem::new("site", "Site"),
                    ],
                    self.selected_family,
                )
                .theme(theme)
                .on_change(move |idx, _, app| {
                    this_seg.update(app, |panel, pctx| {
                        panel.selected_family = idx;
                        pctx.notify();
                    });
                }),
            )
            .child(
                h_flex()
                    .w_full()
                    .gap(gap)
                    .items_center()
                    .child(
                        div().flex_1().child(
                            Input::new("op-kit-home-prompt", self.prompt.clone())
                                .label("Prompt")
                                .theme(theme),
                        ),
                    )
                    .child(
                        Button::new("op-kit-home-generate", "Generate")
                            .primary()
                            .theme(theme)
                            .on_click(move |_, app| {
                                this_gen.update(app, |panel, pctx| {
                                    panel.generate_clicks += 1;
                                    panel.generation_progress = 1.0;
                                    pctx.notify();
                                });
                            }),
                    ),
            )
            .child(
                Progress::new("op-kit-home-progress", self.generation_progress)
                    .label("Generation Progress")
                    .width(260.0)
                    .theme(theme),
            )
            .child(Separator::horizontal("op-kit-home-sep").theme(theme))
            .child(
                ScrollArea::new("op-kit-home-works", self.scroll.clone(), works_list).theme(theme),
            )
    }
}

/// Asset Center / Scene Templates / Prompt Center / Component Browser /
/// Design.md panel built on `jian-kit` `Tabs`, `Input`, `ScrollArea`,
/// `Markdown`, `Badge`, `Button`, and `Separator`.
pub struct AssetCenterKitPanel {
    pub theme: Theme,
    pub tabs: Entity<TabsState>,
    pub filter: Entity<InputState>,
    pub scroll: Entity<ScrollAreaState>,
    pub items: Vec<String>,
    pub design_md_preview: String,
    pub insert_clicks: usize,
}

impl AssetCenterKitPanel {
    pub fn from_editor(_state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let tabs = cx.new_entity(|_| {
            TabsState::new(vec![
                TabItem::new("templates", "Templates"),
                TabItem::new("prompts", "Prompts"),
                TabItem::new("components", "Components"),
                TabItem::new("design-md", "Design.md"),
            ])
        });
        let filter = cx.new_entity(|_| {
            InputState::new("").with_placeholder("Search templates, components, icons...")
        });
        let items = vec![
            "SaaS Hero Card".to_owned(),
            "Pricing Tier Grid".to_owned(),
            "Mobile Navigation Bar".to_owned(),
        ];
        let scroll = cx.new_entity(|_| {
            ScrollAreaState::new(Point2D::new(340.0, 140.0), Point2D::new(340.0, 120.0))
        });
        let design_md_preview =
            "### Design System\n- **Primary**: `#3B82F6`\n- **Radius**: `10px` card chrome"
                .to_owned();
        Self {
            theme,
            tabs,
            filter,
            scroll,
            items,
            design_md_preview,
            insert_clicks: 0,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }
}

impl Render for AssetCenterKitPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let this_insert = cx.entity();

        let mut catalog = v_flex().w_full().gap(6.0);
        for (idx, item) in self.items.iter().enumerate() {
            catalog = catalog.child(
                h_flex()
                    .id(("op-kit-asset-item", idx))
                    .w_full()
                    .h(32.0)
                    .px(10.0)
                    .items_center()
                    .justify_between()
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius_sm)
                    .child(
                        text(item.clone())
                            .color(theme.text_primary)
                            .size(theme.density.font_size() - 1.0),
                    )
                    .child(
                        Badge::new(("op-kit-asset-badge", idx), "Kit")
                            .variant(BadgeVariant::Default)
                            .theme(theme),
                    ),
            );
        }

        v_flex()
            .id("op-kit-asset-center-panel")
            .size_full()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .p(pad)
            .gap(gap)
            .a11y_role(Role::Region)
            .a11y_label("Asset Center Panel")
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        text("Assets & Templates")
                            .color(theme.text_primary)
                            .size(theme.density.font_size() + 1.0)
                            .weight(600),
                    )
                    .child(
                        Button::new("op-kit-asset-insert", "Insert")
                            .primary()
                            .size(ButtonSize::Sm)
                            .theme(theme)
                            .on_click(move |_, app| {
                                this_insert.update(app, |panel, pctx| {
                                    panel.insert_clicks += 1;
                                    pctx.notify();
                                });
                            }),
                    ),
            )
            .child(Tabs::new("op-kit-asset-tabs", self.tabs.clone()).theme(theme))
            .child(
                Input::new("op-kit-asset-filter", self.filter.clone())
                    .label("Search")
                    .theme(theme),
            )
            .child(
                ScrollArea::new("op-kit-asset-scroll", self.scroll.clone(), catalog).theme(theme),
            )
            .child(Separator::horizontal("op-kit-asset-sep").theme(theme))
            .child(
                Markdown::new("op-kit-asset-design-md", self.design_md_preview.clone())
                    .theme(theme),
            )
    }
}

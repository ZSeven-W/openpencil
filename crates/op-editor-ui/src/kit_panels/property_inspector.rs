//! OpenPencil Property Inspector panel built on
//! [`jian_kit::{Tabs, Accordion, ScrubInput, ColorPicker, Select, Button, Slider, Switch, SegmentedControl, Badge, Separator}`].

use jian_kit::prelude::*;
use jian_ui::prelude::*;
use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_core::EditorState;

/// Top-level inspector tab displayed inside [`PropertyInspectorPanel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InspectorTab {
    Design,
    Layout,
    Export,
}

impl InspectorTab {
    pub const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Layout,
            2 => Self::Export,
            _ => Self::Design,
        }
    }
}

/// Property inspector panel combining `Tabs`, `Accordion`, `ScrubInput`,
/// `ColorPicker`, `Select`, `Button`, `Slider`, `Switch`, `SegmentedControl`,
/// `Badge`, and `Separator` from `jian-kit`.
pub struct PropertyInspectorPanel {
    pub theme: Theme,
    pub selected_label: String,
    pub selected_kind: String,
    pub tabs: Entity<TabsState>,
    pub accordion: Entity<AccordionState>,
    pub scrub_x: Entity<ScrubInputState>,
    pub scrub_y: Entity<ScrubInputState>,
    pub scrub_opacity: Entity<ScrubInputState>,
    pub opacity_slider: Entity<SliderState>,
    pub fill_color: Entity<ColorPickerState>,
    pub blend_mode: Entity<SelectState>,
    pub align_index: usize,
    pub clip_content: bool,
    pub apply_clicks: usize,
    pub reset_clicks: usize,
}

impl PropertyInspectorPanel {
    /// Construct a property inspector seeded from `state`'s active selection.
    pub fn from_editor(state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let (selected_label, selected_kind, init_x, init_y, init_opacity, clip_content) =
            match state.selected_node() {
                Some(node) => {
                    let base = node.base();
                    let label = base.name.clone().unwrap_or_else(|| base.id.clone());
                    let kind = match node {
                        jian_ops_schema::node::PenNode::Frame(_) => "Frame",
                        jian_ops_schema::node::PenNode::Group(_) => "Group",
                        jian_ops_schema::node::PenNode::Rectangle(_) => "Rectangle",
                        jian_ops_schema::node::PenNode::Ellipse(_) => "Ellipse",
                        jian_ops_schema::node::PenNode::Text(_) => "Text",
                        jian_ops_schema::node::PenNode::Image(_) => "Image",
                        jian_ops_schema::node::PenNode::Path(_) => "Path",
                        _ => "Node",
                    }
                    .to_owned();
                    let clip = match node {
                        jian_ops_schema::node::PenNode::Frame(f) => {
                            f.container.clip_content.unwrap_or(false)
                        }
                        _ => false,
                    };
                    let x = base.x.unwrap_or(0.0);
                    let y = base.y.unwrap_or(0.0);
                    let opacity = base
                        .opacity
                        .as_ref()
                        .and_then(|v| match v {
                            jian_ops_schema::node::NumberOrExpression::Number(n) => Some(*n),
                            _ => None,
                        })
                        .unwrap_or(1.0)
                        * 100.0;
                    (label, kind, x, y, opacity, clip)
                }
                None => (
                    "Canvas".to_owned(),
                    "Canvas".to_owned(),
                    0.0,
                    0.0,
                    100.0,
                    false,
                ),
            };

        let tabs = cx.new_entity(|_| {
            TabsState::new(vec![
                TabItem::new("design", "Design"),
                TabItem::new("layout", "Layout"),
                TabItem::new("export", "Export"),
            ])
        });
        let accordion = cx.new_entity(|_| {
            let mut acc = AccordionState::new(
                vec![
                    AccordionSection::new(
                        "geometry",
                        "Geometry & Transform",
                        "Drag numeric scrub inputs or enter exact pixel coordinates.",
                    ),
                    AccordionSection::new(
                        "appearance",
                        "Appearance & Blend",
                        "Adjust solid fill color, swatches, and compositing blend mode.",
                    ),
                ],
                true,
            );
            acc.toggle("geometry");
            acc
        });
        let scrub_x = cx.new_entity(|_| {
            ScrubInputState::new(init_x, -10_000.0, 10_000.0)
                .with_step(1.0)
                .with_unit("px")
                .with_precision(0)
        });
        let scrub_y = cx.new_entity(|_| {
            ScrubInputState::new(init_y, -10_000.0, 10_000.0)
                .with_step(1.0)
                .with_unit("px")
                .with_precision(0)
        });
        let scrub_opacity = cx.new_entity(|_| {
            ScrubInputState::new(init_opacity, 0.0, 100.0)
                .with_step(1.0)
                .with_unit("%")
                .with_precision(0)
        });
        let opacity_slider =
            cx.new_entity(|_| SliderState::new(init_opacity, 0.0, 100.0).with_step(1.0));
        let fill_color = cx.new_entity(|_| {
            ColorPickerState::from_color(theme.accent).with_swatches(vec![
                Color::rgb_u8(59, 130, 246),
                Color::rgb_u8(16, 185, 129),
                Color::rgb_u8(245, 158, 11),
                Color::rgb_u8(239, 68, 68),
                Color::rgb_u8(255, 255, 255),
            ])
        });
        let blend_mode = cx.new_entity(|_| {
            let mut st = SelectState::new(vec![
                SelectOption::new("normal", "Normal"),
                SelectOption::new("multiply", "Multiply"),
                SelectOption::new("screen", "Screen"),
                SelectOption::new("overlay", "Overlay"),
            ]);
            let _ = st.select_index(0);
            st
        });

        Self {
            theme,
            selected_label,
            selected_kind,
            tabs,
            accordion,
            scrub_x,
            scrub_y,
            scrub_opacity,
            opacity_slider,
            fill_color,
            blend_mode,
            align_index: 0,
            clip_content,
            apply_clicks: 0,
            reset_clicks: 0,
        }
    }

    /// Update the panel's [`Theme`] and [`Density`].
    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// Active [`InspectorTab`] currently selected in [`Self::tabs`].
    pub fn active_tab(&self, app: &App) -> InspectorTab {
        InspectorTab::from_index(self.tabs.read(app).active_index())
    }

    /// Reset transform scrub inputs back to `(0, 0, 100%)`.
    pub fn reset_transform(&mut self, cx: &mut Context<Self>) {
        self.reset_clicks += 1;
        cx.defer(|this, ctx| {
            let sx = this.scrub_x.clone();
            let sy = this.scrub_y.clone();
            let so = this.scrub_opacity.clone();
            let sl = this.opacity_slider.clone();
            ctx.update_entity(&sx, |s, sctx| {
                s.set_value(0.0);
                sctx.notify();
            });
            ctx.update_entity(&sy, |s, sctx| {
                s.set_value(0.0);
                sctx.notify();
            });
            ctx.update_entity(&so, |s, sctx| {
                s.set_value(100.0);
                sctx.notify();
            });
            ctx.update_entity(&sl, |s, sctx| {
                s.set_value(100.0);
                sctx.notify();
            });
        });
        cx.notify();
    }
}

impl Render for PropertyInspectorPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let active_tab = InspectorTab::from_index(self.tabs.read(cx.app()).active_index());

        let this_apply = cx.entity();
        let this_reset = cx.entity();
        let this_clip = cx.entity();
        let this_align = cx.entity();

        let tab_body = match active_tab {
            InspectorTab::Design => v_flex()
                .w_full()
                .gap(gap)
                .child(
                    h_flex()
                        .w_full()
                        .gap(gap)
                        .child(
                            ScrubInput::new("op-kit-scrub-x", "X", self.scrub_x.clone())
                                .theme(theme),
                        )
                        .child(
                            ScrubInput::new("op-kit-scrub-y", "Y", self.scrub_y.clone())
                                .theme(theme),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap(gap)
                        .items_center()
                        .child(
                            ScrubInput::new(
                                "op-kit-scrub-opacity",
                                "Opacity",
                                self.scrub_opacity.clone(),
                            )
                            .theme(theme),
                        )
                        .child(
                            Slider::new(
                                "op-kit-inspector-opacity-slider",
                                "Opacity Slider",
                                self.opacity_slider.clone(),
                            )
                            .width(120.0)
                            .theme(theme),
                        ),
                )
                .child(
                    Switch::new(
                        "op-kit-inspector-clip-switch",
                        "Clip Content",
                        self.clip_content,
                    )
                    .theme(theme)
                    .on_change(move |checked, _, app| {
                        this_clip.update(app, |panel, ctx| {
                            panel.clip_content = checked;
                            ctx.notify();
                        });
                    }),
                )
                .child(ColorPicker::new("op-kit-fill-color", self.fill_color.clone()).theme(theme))
                .child(
                    Select::new("op-kit-blend-select", self.blend_mode.clone())
                        .placeholder("Blend mode")
                        .menu_bounds(Rect::xywh(620.0, 420.0, 220.0, 148.0))
                        .theme(theme),
                ),
            InspectorTab::Layout => v_flex()
                .w_full()
                .p(8.0)
                .gap(gap)
                .rounded(theme.radius_md)
                .bg(theme.surface_elevated)
                .child(
                    text("Auto-Layout Flex & Grid Constraints")
                        .size(theme.density.font_size())
                        .color(theme.text_secondary),
                )
                .child(
                    SegmentedControl::new(
                        "op-kit-inspector-align-seg",
                        "Horizontal Alignment",
                        vec![
                            SegmentItem::new("left", "Left"),
                            SegmentItem::new("center", "Center"),
                            SegmentItem::new("right", "Right"),
                        ],
                        self.align_index,
                    )
                    .theme(theme)
                    .on_change(move |idx, _, app| {
                        this_align.update(app, |panel, ctx| {
                            panel.align_index = idx;
                            ctx.notify();
                        });
                    }),
                ),
            InspectorTab::Export => v_flex()
                .w_full()
                .p(8.0)
                .gap(gap)
                .rounded(theme.radius_md)
                .bg(theme.surface_elevated)
                .child(
                    text("Pure-Rust Export: PNG / zenwebp / SVG / krilla PDF")
                        .size(theme.density.font_size())
                        .color(theme.text_secondary),
                ),
        };

        v_flex()
            .id("op-kit-inspector-panel")
            .size_full()
            .p(pad)
            .gap(gap)
            .rounded(theme.radius_lg)
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .a11y_role(jian_ui::accesskit::Role::Region)
            .a11y_label("Property Inspector")
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        text(format!("Inspector — {}", self.selected_label))
                            .size(theme.density.font_size())
                            .weight(700)
                            .color(theme.text_primary),
                    )
                    .child(
                        Badge::new("op-kit-inspector-kind-badge", self.selected_kind.clone())
                            .variant(BadgeVariant::Accent)
                            .theme(theme),
                    ),
            )
            .child(Separator::horizontal("op-kit-inspector-sep-top").theme(theme))
            .child(
                Tabs::new("op-kit-inspector-tabs", self.tabs.clone())
                    .panel(tab_body)
                    .theme(theme),
            )
            .child(
                Accordion::new("op-kit-inspector-accordion", self.accordion.clone()).theme(theme),
            )
            .child(Separator::horizontal("op-kit-inspector-sep-actions").theme(theme))
            .child(
                h_flex()
                    .w_full()
                    .gap(gap)
                    .child(
                        Button::new("op-kit-inspector-apply", "Apply")
                            .primary()
                            .theme(theme)
                            .on_click(move |_, app| {
                                this_apply.update(app, |panel, ctx| {
                                    panel.apply_clicks += 1;
                                    ctx.notify();
                                });
                            }),
                    )
                    .child(
                        Button::new("op-kit-inspector-reset", "Reset")
                            .outline()
                            .theme(theme)
                            .on_click(move |_, app| {
                                this_reset.update(app, |panel, ctx| {
                                    panel.reset_transform(ctx);
                                });
                            }),
                    ),
            )
    }
}

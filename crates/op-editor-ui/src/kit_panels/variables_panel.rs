//! OpenPencil Design Variables panel built on
//! [`jian_kit::{Input, Select, ColorPicker, Button, ScrollArea, Badge, Switch, SegmentedControl, Separator}`].

use jian_kit::prelude::*;
use jian_ops_schema::variable::{VariableDefinition, VariableKind, VariableScalar, VariableValue};
use jian_ui::accesskit::Role;
use jian_ui::prelude::*;
use op_editor_core::EditorState;

/// Summary row for a single design variable displayed inside [`VariablesKitPanel`].
#[derive(Debug, Clone, PartialEq)]
pub struct VariableRowEntry {
    pub name: String,
    pub kind: VariableKind,
    pub value_text: String,
    pub color: Option<Color>,
}

/// Design variables & theme tokens panel built on `jian-kit` primitives.
pub struct VariablesKitPanel {
    pub theme: Theme,
    pub rows: Vec<VariableRowEntry>,
    pub theme_axes: Vec<String>,
    pub active_axis_index: usize,
    pub show_resolved: bool,
    pub search: Entity<InputState>,
    pub new_kind: Entity<SelectState>,
    pub swatch_picker: Entity<ColorPickerState>,
    pub scroll: Entity<ScrollAreaState>,
    pub add_clicks: usize,
}

impl VariablesKitPanel {
    /// Construct a variables panel seeded from `state.doc.variables` and `state.doc.themes`.
    pub fn from_editor(state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let mut rows = Vec::new();
        if let Some(vars) = state.doc.variables.as_ref() {
            for (name, def) in vars {
                rows.push(entry_from_def(name, def));
            }
        }
        if rows.is_empty() {
            rows.push(VariableRowEntry {
                name: "brand.primary".to_owned(),
                kind: VariableKind::Color,
                value_text: "#3B82F6".to_owned(),
                color: Some(Color::rgb_u8(59, 130, 246)),
            });
            rows.push(VariableRowEntry {
                name: "space.md".to_owned(),
                kind: VariableKind::Number,
                value_text: "16".to_owned(),
                color: None,
            });
        }
        let theme_axes = state
            .doc
            .themes
            .as_ref()
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_else(|| vec!["mode".to_owned()]);
        let first_color = rows.iter().find_map(|r| r.color).unwrap_or(theme.accent);
        let content_h = ((rows.len() as f32) * 36.0 + 16.0).max(180.0);

        let search = cx.new_entity(|_| InputState::new("").with_placeholder("Filter variables..."));
        let new_kind = cx.new_entity(|_| {
            let mut st = SelectState::new(vec![
                SelectOption::new("color", "Color"),
                SelectOption::new("number", "Number"),
                SelectOption::new("string", "String"),
                SelectOption::new("boolean", "Boolean"),
            ]);
            let _ = st.select_index(0);
            st
        });
        let swatch_picker = cx.new_entity(|_| {
            ColorPickerState::from_color(first_color).with_swatches(vec![
                Color::rgb_u8(59, 130, 246),
                Color::rgb_u8(16, 185, 129),
                Color::rgb_u8(245, 158, 11),
                Color::rgb_u8(239, 68, 68),
            ])
        });
        let scroll = cx.new_entity(|_| {
            ScrollAreaState::new(Point2D::new(300.0, content_h), Point2D::new(300.0, 140.0))
        });

        Self {
            theme,
            rows,
            theme_axes,
            active_axis_index: 0,
            show_resolved: true,
            search,
            new_kind,
            swatch_picker,
            scroll,
            add_clicks: 0,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// Filter visible rows against the live search input query.
    pub fn filtered_rows(&self, app: &App) -> Vec<&VariableRowEntry> {
        let query = self.search.read(app).value().trim().to_ascii_lowercase();
        if query.is_empty() {
            return self.rows.iter().collect();
        }
        self.rows
            .iter()
            .filter(|r| {
                r.name.to_ascii_lowercase().contains(&query)
                    || r.value_text.to_ascii_lowercase().contains(&query)
            })
            .collect()
    }

    /// Append a new variable row matching the currently selected kind and color swatch.
    pub fn add_variable(&mut self, cx: &mut Context<Self>) {
        self.add_clicks += 1;
        let kind_key = self
            .new_kind
            .read(cx.app())
            .selected()
            .map(|opt| opt.value.as_str())
            .unwrap_or("color");
        let swatch_color = self.swatch_picker.read(cx.app()).to_color();
        let idx = self.rows.len() + 1;
        let entry = match kind_key {
            "number" => VariableRowEntry {
                name: format!("token.num_{idx}"),
                kind: VariableKind::Number,
                value_text: "12".to_owned(),
                color: None,
            },
            "string" => VariableRowEntry {
                name: format!("token.label_{idx}"),
                kind: VariableKind::String,
                value_text: "OpenPencil".to_owned(),
                color: None,
            },
            "boolean" => VariableRowEntry {
                name: format!("token.flag_{idx}"),
                kind: VariableKind::Boolean,
                value_text: "true".to_owned(),
                color: None,
            },
            _ => VariableRowEntry {
                name: format!("token.color_{idx}"),
                kind: VariableKind::Color,
                value_text: format_hex(swatch_color),
                color: Some(swatch_color),
            },
        };
        self.rows.push(entry);
        let content_h = ((self.rows.len() as f32) * 36.0 + 16.0).max(180.0);
        let scroll = self.scroll.clone();
        cx.defer(move |_, ctx| {
            ctx.update_entity(&scroll, |st, sctx| {
                st.content_size.y = content_h;
                sctx.notify();
            });
        });
        cx.notify();
    }

    /// Write current panel rows back into `state.doc.variables`.
    pub fn sync_to_editor(&self, state: &mut EditorState) {
        let map = state.doc.variables.get_or_insert_with(Default::default);
        for row in &self.rows {
            let scalar = match row.kind {
                VariableKind::Number => {
                    VariableScalar::Num(row.value_text.parse::<f64>().unwrap_or(0.0))
                }
                VariableKind::Boolean => VariableScalar::Bool(row.value_text == "true"),
                VariableKind::Color | VariableKind::String => {
                    VariableScalar::Str(row.value_text.clone())
                }
            };
            map.insert(
                row.name.clone(),
                VariableDefinition {
                    kind: row.kind.clone(),
                    value: VariableValue::Scalar(scalar),
                },
            );
        }
    }
}

impl Render for VariablesKitPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let rows: Vec<VariableRowEntry> =
            self.filtered_rows(cx.app()).into_iter().cloned().collect();
        let axis_items: Vec<SegmentItem> = self
            .theme_axes
            .iter()
            .enumerate()
            .map(|(i, axis)| SegmentItem::new(format!("axis-{i}"), axis.clone()))
            .collect();
        let active_axis_idx = self
            .active_axis_index
            .min(axis_items.len().saturating_sub(1));
        let this_add = cx.entity();
        let this_axis = cx.entity();
        let this_resolved = cx.entity();

        let mut list = v_flex().w_full().gap(4.0);
        for (idx, row) in rows.iter().enumerate() {
            let badge = kind_badge(&row.kind);
            let value_display = if self.show_resolved {
                row.value_text.clone()
            } else {
                format!("${}", row.name)
            };
            list = list.child(
                h_flex()
                    .id(("op-kit-var-row", idx))
                    .w_full()
                    .h(32.0)
                    .px(8.0)
                    .items_center()
                    .justify_between()
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius_sm)
                    .child(
                        h_flex()
                            .gap(6.0)
                            .items_center()
                            .when_some(row.color, |d, c| {
                                d.child(
                                    div()
                                        .w(12.0)
                                        .h(12.0)
                                        .rounded(3.0)
                                        .bg(c)
                                        .border_1()
                                        .border_color(theme.border_strong),
                                )
                            })
                            .child(
                                text(row.name.clone())
                                    .color(theme.text_primary)
                                    .size(theme.density.font_size() - 1.0),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(6.0)
                            .items_center()
                            .child(
                                Badge::new(("op-kit-var-kind-badge", idx), badge)
                                    .variant(BadgeVariant::Outline)
                                    .theme(theme),
                            )
                            .child(
                                text(value_display)
                                    .color(theme.text_secondary)
                                    .size((theme.density.font_size() - 1.5).max(10.0)),
                            ),
                    ),
            );
        }

        v_flex()
            .id("op-kit-variables-panel")
            .size_full()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .p(pad)
            .gap(gap)
            .a11y_role(Role::Region)
            .a11y_label("Variables Panel")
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
                                text("Variables")
                                    .color(theme.text_primary)
                                    .size(theme.density.font_size() + 1.0)
                                    .weight(600),
                            )
                            .child(
                                Badge::new(
                                    "op-kit-variables-count-badge",
                                    format!("{} tokens", rows.len()),
                                )
                                .variant(BadgeVariant::Default)
                                .theme(theme),
                            ),
                    )
                    .child(
                        Switch::new(
                            "op-kit-variables-resolved-switch",
                            "Resolved",
                            self.show_resolved,
                        )
                        .theme(theme)
                        .on_change(move |checked, _, app| {
                            this_resolved.update(app, |panel, ctx| {
                                panel.show_resolved = checked;
                                ctx.notify();
                            });
                        }),
                    ),
            )
            .child(
                SegmentedControl::new(
                    "op-kit-variables-axis-seg",
                    "Theme Axis",
                    axis_items,
                    active_axis_idx,
                )
                .theme(theme)
                .on_change(move |idx, _, app| {
                    this_axis.update(app, |panel, ctx| {
                        panel.active_axis_index = idx;
                        ctx.notify();
                    });
                }),
            )
            .child(Separator::horizontal("op-kit-variables-sep-top").theme(theme))
            .child(
                Input::new("op-kit-variables-search", self.search.clone())
                    .label("Filter")
                    .theme(theme),
            )
            .child(
                ScrollArea::new("op-kit-variables-scroll", self.scroll.clone(), list).theme(theme),
            )
            .child(Separator::horizontal("op-kit-variables-sep-footer").theme(theme))
            .child(
                h_flex()
                    .w_full()
                    .gap(gap)
                    .items_center()
                    .child(
                        div().flex_1().child(
                            Select::new("op-kit-variables-kind", self.new_kind.clone())
                                .placeholder("Kind")
                                .theme(theme),
                        ),
                    )
                    .child(
                        Button::new("op-kit-variables-add", "Add Token")
                            .primary()
                            .theme(theme)
                            .on_click(move |_, app| {
                                this_add.update(app, |panel, pctx| panel.add_variable(pctx));
                            }),
                    ),
            )
            .child(
                ColorPicker::new("op-kit-variables-swatch", self.swatch_picker.clone())
                    .theme(theme),
            )
    }
}

fn entry_from_def(name: &str, def: &VariableDefinition) -> VariableRowEntry {
    let scalar = match &def.value {
        VariableValue::Scalar(s) => Some(s),
        VariableValue::Themed(list) => list.first().map(|t| &t.value),
    };
    let value_text = match scalar {
        Some(VariableScalar::Bool(b)) => b.to_string(),
        Some(VariableScalar::Num(n)) => format!("{n}"),
        Some(VariableScalar::Str(s)) => s.clone(),
        None => String::new(),
    };
    let color = if matches!(def.kind, VariableKind::Color) {
        parse_hex_color(&value_text)
    } else {
        None
    };
    VariableRowEntry {
        name: name.to_owned(),
        kind: def.kind.clone(),
        value_text,
        color,
    }
}

fn kind_badge(kind: &VariableKind) -> &'static str {
    match kind {
        VariableKind::Color => "Color",
        VariableKind::Number => "Num",
        VariableKind::Boolean => "Bool",
        VariableKind::String => "Str",
    }
}

fn parse_hex_color(hex: &str) -> Option<Color> {
    let clean = hex.trim().strip_prefix('#')?;
    if clean.len() < 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some(Color::rgb_u8(r, g, b))
}

fn format_hex(c: Color) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        (c.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.b.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

//! OpenPencil Export Settings panel built on
//! [`jian_kit::{Tabs, Select, ScrubInput, Button}`].

use jian_kit::prelude::*;
use jian_ui::accesskit::Role;
use jian_ui::prelude::*;
use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_core::EditorState;

/// Export output format selected in [`ExportKitPanel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    Png,
    WebP,
    Svg,
    Pdf,
}

impl ExportFormat {
    pub const fn from_tab_index(index: usize) -> Self {
        match index {
            1 => Self::WebP,
            2 => Self::Svg,
            3 => Self::Pdf,
            _ => Self::Png,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::WebP => "webp",
            Self::Svg => "svg",
            Self::Pdf => "pdf",
        }
    }
}

/// Resolved export request emitted when the user triggers export.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportRequestSpec {
    pub target_name: String,
    pub format: ExportFormat,
    pub scale: f32,
    pub quality_percent: u8,
    pub output_width: u32,
    pub output_height: u32,
}

/// Export configuration panel built on `jian-kit` `Tabs`, `Select`,
/// `ScrubInput`, and `Button`.
pub struct ExportKitPanel {
    pub theme: Theme,
    pub target_name: String,
    pub base_width: f32,
    pub base_height: f32,
    pub format_tabs: Entity<TabsState>,
    pub scale_select: Entity<SelectState>,
    pub quality_scrub: Entity<ScrubInputState>,
    pub exported_specs: Vec<ExportRequestSpec>,
}

impl ExportKitPanel {
    /// Construct an export panel seeded from `state`'s active selection bounds.
    pub fn from_editor(state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let (target_name, base_width, base_height) = match state.selected_node() {
            Some(node) => {
                let base = node.base();
                let name = base.name.clone().unwrap_or_else(|| base.id.clone());
                let (w, h) = node_dimensions(node).unwrap_or((480.0, 320.0));
                (name, w.max(1.0), h.max(1.0))
            }
            None => ("Active Page".to_owned(), 1440.0, 900.0),
        };

        let format_tabs = cx.new_entity(|_| {
            TabsState::new(vec![
                TabItem::new("png", "PNG"),
                TabItem::new("webp", "WebP"),
                TabItem::new("svg", "SVG"),
                TabItem::new("pdf", "PDF"),
            ])
        });
        let scale_select = cx.new_entity(|_| {
            let mut st = SelectState::new(vec![
                SelectOption::new("1", "1x"),
                SelectOption::new("2", "2x"),
                SelectOption::new("3", "3x"),
                SelectOption::new("4", "4x"),
            ]);
            let _ = st.select_index(1);
            st
        });
        let quality_scrub = cx.new_entity(|_| {
            ScrubInputState::new(90.0, 10.0, 100.0)
                .with_step(5.0)
                .with_unit("%")
                .with_precision(0)
        });

        Self {
            theme,
            target_name,
            base_width,
            base_height,
            format_tabs,
            scale_select,
            quality_scrub,
            exported_specs: Vec::new(),
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn active_format(&self, app: &App) -> ExportFormat {
        ExportFormat::from_tab_index(self.format_tabs.read(app).active_index())
    }

    pub fn active_scale(&self, app: &App) -> f32 {
        self.scale_select
            .read(app)
            .selected()
            .and_then(|opt| opt.value.parse::<f32>().ok())
            .unwrap_or(1.0)
    }

    /// Snapshot the resolved [`ExportRequestSpec`] for the current control values.
    pub fn current_spec(&self, app: &App) -> ExportRequestSpec {
        let format = self.active_format(app);
        let scale = self.active_scale(app);
        let quality = self
            .quality_scrub
            .read(app)
            .value()
            .clamp(10.0, 100.0)
            .round() as u8;
        ExportRequestSpec {
            target_name: self.target_name.clone(),
            format,
            scale,
            quality_percent: quality,
            output_width: (self.base_width * scale).round().max(1.0) as u32,
            output_height: (self.base_height * scale).round().max(1.0) as u32,
        }
    }

    /// Record an export trigger using the current panel configuration.
    pub fn trigger_export(&mut self, cx: &mut Context<Self>) -> ExportRequestSpec {
        let spec = self.current_spec(cx.app());
        self.exported_specs.push(spec.clone());
        cx.notify();
        spec
    }
}

impl Render for ExportKitPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let spec = self.current_spec(cx.app());
        let readout = format!(
            "{}.{} · {} × {} px ({}x)",
            spec.target_name,
            spec.format.extension(),
            spec.output_width,
            spec.output_height,
            spec.scale
        );
        let this_export = cx.entity();

        v_flex()
            .id("op-kit-export-panel")
            .size_full()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .p(pad)
            .gap(gap)
            .a11y_role(Role::Region)
            .a11y_label("Export Panel")
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        text("Export")
                            .color(theme.text_primary)
                            .size(theme.density.font_size() + 1.0)
                            .weight(600),
                    )
                    .child(
                        text(self.target_name.clone())
                            .color(theme.text_muted)
                            .size((theme.density.font_size() - 1.0).max(10.0)),
                    ),
            )
            .child(Tabs::new("op-kit-export-format-tabs", self.format_tabs.clone()).theme(theme))
            .child(
                h_flex()
                    .w_full()
                    .gap(gap)
                    .child(
                        div().flex_1().child(
                            Select::new("op-kit-export-scale", self.scale_select.clone())
                                .placeholder("Scale")
                                .theme(theme),
                        ),
                    )
                    .child(
                        div().flex_1().child(
                            ScrubInput::new(
                                "op-kit-export-quality",
                                "Quality",
                                self.quality_scrub.clone(),
                            )
                            .theme(theme),
                        ),
                    ),
            )
            .child(
                div()
                    .id("op-kit-export-preview-meta")
                    .w_full()
                    .p(8.0)
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius_md)
                    .child(
                        text(readout)
                            .color(theme.text_secondary)
                            .size(theme.density.font_size() - 1.0),
                    ),
            )
            .child(
                Button::new(
                    "op-kit-export-run",
                    format!("Export {}", spec.format.extension().to_ascii_uppercase()),
                )
                .primary()
                .theme(theme)
                .on_click(move |_, app| {
                    this_export.update(app, |panel, pctx| {
                        let _ = panel.trigger_export(pctx);
                    });
                }),
            )
    }
}

fn node_dimensions(node: &jian_ops_schema::node::PenNode) -> Option<(f32, f32)> {
    Some((node.width_px()? as f32, node.height_px()? as f32))
}

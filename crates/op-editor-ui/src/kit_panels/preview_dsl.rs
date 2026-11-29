//! OpenPencil Live `.op` Preview panel built on [`jian_ui::OpDslView`].
//!
//! Enforces spec §5.4 single reactive boundary: `.op` `$app.*` signals stay
//! inside `jian_core::Runtime` and bridge strictly one-way into `jian-ui` via
//! `Entity<OpDslView>` `cx.notify()`.

use jian_kit::prelude::*;
use jian_ui::prelude::*;

use super::KitPanelResult;

/// Initial interactive `.op` preview document with a live `$app.clicks` signal
/// and AccessKit `semantics` annotations.
pub const PREVIEW_DSL_SAMPLE_V1: &str = r##"{
  "formatVersion": "1.0",
  "version": "1.0.0",
  "id": "op-kit-preview-dsl",
  "app": {
    "name": "OpenPencil Live Preview",
    "version": "1.0.0",
    "id": "dev.openpencil.preview",
    "entry": "/"
  },
  "state": {
    "clicks": { "type": "number", "default": 0 }
  },
  "children": [
    {
      "type": "frame",
      "id": "preview-root",
      "width": 440,
      "height": 280,
      "cornerRadius": 10,
      "fill": [{ "type": "solid", "color": "#182235" }],
      "children": [
        {
          "type": "text",
          "id": "preview-title",
          "x": 20,
          "y": 18,
          "content": "OpenPencil .op Live Preview (V1)",
          "fill": [{ "type": "solid", "color": "#f8fafc" }],
          "semantics": {
            "role": "heading",
            "label": "OpenPencil Preview V1"
          }
        },
        {
          "type": "frame",
          "id": "preview-cta-btn",
          "x": 20,
          "y": 60,
          "width": 200,
          "height": 48,
          "cornerRadius": 8,
          "fill": [{ "type": "solid", "color": "#3b82f6" }],
          "events": {
            "onTap": [{ "set": { "$app.clicks": "$app.clicks + 1" } }]
          },
          "semantics": {
            "role": "button",
            "label": "Increment Preview Counter"
          },
          "children": [
            {
              "type": "text",
              "id": "preview-cta-label",
              "x": 16,
              "y": 15,
              "content": "Tap Prototype (+1)",
              "fill": [{ "type": "solid", "color": "#ffffff" }]
            }
          ]
        },
        {
          "type": "text",
          "id": "preview-readout",
          "x": 20,
          "y": 132,
          "content": "Clicks: 0",
          "bindings": { "content": "'Clicks: ' + $app.clicks" },
          "fill": [{ "type": "solid", "color": "#38bdf8" }]
        }
      ]
    }
  ]
}"##;

/// Hot-reloaded V2 `.op` preview document preserving `$app.clicks` across reload.
pub const PREVIEW_DSL_SAMPLE_V2: &str = r##"{
  "formatVersion": "1.0",
  "version": "1.0.0",
  "id": "op-kit-preview-dsl",
  "app": {
    "name": "OpenPencil Live Preview",
    "version": "2.0.0",
    "id": "dev.openpencil.preview",
    "entry": "/"
  },
  "state": {
    "clicks": { "type": "number", "default": 0 }
  },
  "children": [
    {
      "type": "frame",
      "id": "preview-root",
      "width": 440,
      "height": 280,
      "cornerRadius": 10,
      "fill": [{ "type": "solid", "color": "#112822" }],
      "children": [
        {
          "type": "text",
          "id": "preview-title",
          "x": 20,
          "y": 18,
          "content": "OpenPencil .op Live Preview (V2)",
          "fill": [{ "type": "solid", "color": "#ecfdf5" }],
          "semantics": {
            "role": "heading",
            "label": "OpenPencil Preview V2"
          }
        },
        {
          "type": "frame",
          "id": "preview-cta-btn",
          "x": 20,
          "y": 60,
          "width": 200,
          "height": 48,
          "cornerRadius": 8,
          "fill": [{ "type": "solid", "color": "#10b981" }],
          "events": {
            "onTap": [{ "set": { "$app.clicks": "$app.clicks + 1" } }]
          },
          "semantics": {
            "role": "button",
            "label": "Increment Preview Counter V2"
          },
          "children": [
            {
              "type": "text",
              "id": "preview-cta-label",
              "x": 16,
              "y": 15,
              "content": "Tap V2 Prototype (+1)",
              "fill": [{ "type": "solid", "color": "#052e16" }]
            }
          ]
        },
        {
          "type": "text",
          "id": "preview-readout",
          "x": 20,
          "y": 132,
          "content": "Clicks: 0",
          "bindings": { "content": "'Preserved Clicks: ' + $app.clicks" },
          "fill": [{ "type": "solid", "color": "#6ee7b7" }]
        }
      ]
    }
  ]
}"##;

/// Live `.op` preview panel wrapping [`jian_ui::OpDslView`] with hot-reload
/// controls and one-way dirty notification observation.
pub struct PreviewDslPanel {
    pub theme: Theme,
    pub op_view: Entity<OpDslView>,
    pub op_notify_count: usize,
    pub is_v2: bool,
    _op_subscription: Subscription,
}

impl PreviewDslPanel {
    /// Create a preview panel loaded with [`PREVIEW_DSL_SAMPLE_V1`].
    pub fn with_default_sample(theme: Theme, cx: &mut Context<Self>) -> KitPanelResult<Self> {
        Self::from_source(PREVIEW_DSL_SAMPLE_V1, theme, cx)
    }

    /// Create a preview panel from arbitrary `.op` JSON/DSL source.
    pub fn from_source(src: &str, theme: Theme, cx: &mut Context<Self>) -> KitPanelResult<Self> {
        let initial = OpDslView::from_source(src)?.with_id("op-kit-preview-dsl-view");
        Ok(Self::from_op_view(initial, theme, cx))
    }

    /// Wrap an already-parsed [`OpDslView`] in a [`PreviewDslPanel`].
    pub fn from_op_view(op_view: OpDslView, theme: Theme, cx: &mut Context<Self>) -> Self {
        let op_view = cx.new_entity(|_| op_view.with_id("op-kit-preview-dsl-view"));
        let sub = cx.observe(&op_view, |this, _, ctx| {
            this.op_notify_count += 1;
            ctx.notify();
        });
        Self {
            theme,
            op_view,
            op_notify_count: 0,
            is_v2: false,
            _op_subscription: sub,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// Hot-reload `.op` source while preserving live `$app.*` signal state.
    pub fn hot_reload(&mut self, src: &str, cx: &mut Context<Self>) -> KitPanelResult<()> {
        let owned = src.to_owned();
        cx.defer(move |this, ctx| {
            let view = this.op_view.clone();
            let _ = ctx.update_entity(&view, |v, vctx| v.hot_reload_str(&owned, vctx));
        });
        cx.notify();
        Ok(())
    }

    /// Read a numeric `$app.<name>` value from the embedded `.op` runtime (diagnostics/tests).
    pub fn read_app_number(&self, key: &str, app: &App) -> f64 {
        self.op_view
            .read(app)
            .runtime()
            .state
            .app_snapshot()
            .get(key)
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
    }
}

impl Render for PreviewDslPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let this_reload = cx.entity();
        let version_tag = if self.is_v2 { "V2" } else { "V1" };

        v_flex()
            .id("op-kit-preview-panel")
            .size_full()
            .p(pad)
            .gap(gap)
            .rounded(theme.radius_lg)
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .a11y_role(jian_ui::accesskit::Role::Region)
            .a11y_label("Live .op Preview Panel")
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        text(format!("Live .op Preview ({version_tag})"))
                            .size(theme.density.font_size())
                            .weight(700)
                            .color(theme.text_primary),
                    )
                    .child(
                        Button::new("op-kit-preview-reload", "Hot Reload .op")
                            .secondary()
                            .size(ButtonSize::Sm)
                            .theme(theme)
                            .on_click(move |_, app| {
                                this_reload.update(app, |panel, ctx| {
                                    panel.is_v2 = !panel.is_v2;
                                    let next_src = if panel.is_v2 {
                                        PREVIEW_DSL_SAMPLE_V2
                                    } else {
                                        PREVIEW_DSL_SAMPLE_V1
                                    };
                                    let _ = panel.hot_reload(next_src, ctx);
                                });
                            }),
                    ),
            )
            .child(div().w_full().flex_1().child(self.op_view.clone()))
    }
}

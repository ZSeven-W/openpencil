//! OpenPencil AI Design Chat panel built on
//! [`jian_kit::{Markdown, ScrollArea, Input, TextArea, Combobox, Badge, Progress, Separator, Button}`].

use jian_kit::prelude::*;
use jian_ui::accesskit::Role;
use jian_ui::prelude::*;
use op_editor_core::chat::ChatRole;
use op_editor_core::EditorState;

/// One rendered chat message entry inside [`AiChatKitPanel`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiChatEntry {
    pub role: ChatRole,
    pub markdown: String,
}

/// AI assistant panel combining
/// `jian_kit::{Markdown, ScrollArea, Input, TextArea, Combobox, Badge, Progress, Separator, Button}`.
pub struct AiChatKitPanel {
    pub theme: Theme,
    pub messages: Vec<AiChatEntry>,
    pub scroll: Entity<ScrollAreaState>,
    pub prompt: Entity<InputState>,
    pub multiline_prompt: Entity<TextAreaState>,
    pub multiline_mode: bool,
    pub model_selector: Entity<SelectState>,
    pub streaming_progress: Option<f32>,
    pub sent_count: usize,
}

impl AiChatKitPanel {
    /// Construct an AI chat panel seeded from `state.chat.messages` and
    /// `state.chat.available_models`.
    pub fn from_editor(state: &EditorState, theme: Theme, cx: &mut Context<Self>) -> Self {
        let mut messages: Vec<AiChatEntry> = state
            .chat
            .messages
            .iter()
            .map(|msg| AiChatEntry {
                role: msg.role,
                markdown: msg.content.clone(),
            })
            .collect();
        if messages.is_empty() {
            messages.push(AiChatEntry {
                role: ChatRole::Assistant,
                markdown: "## OpenPencil AI\nDescribe a layout or ask to refine **tokens**, `auto-layout`, or export settings.".to_owned(),
            });
        }
        let content_h = estimated_transcript_height(&messages);
        let scroll = cx.new_entity(|_| {
            ScrollAreaState::new(Point2D::new(340.0, content_h), Point2D::new(340.0, 260.0))
        });
        let prompt = cx.new_entity(|_| {
            InputState::new("").with_placeholder("Ask OpenPencil AI to design or refine...")
        });
        let multiline_prompt = cx.new_entity(|_| {
            TextAreaState::new("")
                .with_placeholder("Write a multi-line design brief...")
                .with_wrap_columns(44)
        });
        let mut model_options: Vec<SelectOption> = state
            .chat
            .available_models
            .iter()
            .map(|entry| SelectOption::new(entry.value.clone(), entry.display_name.clone()))
            .collect();
        if model_options.is_empty() {
            model_options.push(SelectOption::new("default", "Default Model"));
        }
        let selected_idx = state
            .chat
            .selected_model
            .min(model_options.len().saturating_sub(1));
        let model_selector = cx.new_entity(|_| {
            let mut st = SelectState::new(model_options);
            let _ = st.select_index(selected_idx);
            st
        });
        let streaming_progress = (state.chat.agents_running.0 > 0).then_some(0.35);
        Self {
            theme,
            messages,
            scroll,
            prompt,
            multiline_prompt,
            multiline_mode: false,
            model_selector,
            streaming_progress,
            sent_count: 0,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// Return the currently selected model value from the `Combobox` state.
    pub fn selected_model_id(&self, app: &App) -> Option<String> {
        self.model_selector
            .read(app)
            .selected()
            .map(|opt| opt.value.clone())
    }

    /// Update the optional streaming/generation progress bar (`None` hides it).
    pub fn set_streaming_progress(&mut self, progress: Option<f32>, cx: &mut Context<Self>) {
        self.streaming_progress = progress.map(|v| v.clamp(0.0, 1.0));
        cx.notify();
    }

    /// Toggle between single-line `Input` and multi-line `TextArea` composers.
    pub fn toggle_multiline(&mut self, cx: &mut Context<Self>) {
        self.multiline_mode = !self.multiline_mode;
        cx.notify();
    }

    /// Submit the active prompt composer as a user message and clear it.
    /// Returns `Some(text)` when a non-empty prompt was submitted.
    pub fn submit_prompt(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let trimmed = if self.multiline_mode {
            self.multiline_prompt
                .read(cx.app())
                .value()
                .trim()
                .to_owned()
        } else {
            self.prompt.read(cx.app()).value().trim().to_owned()
        };
        if trimmed.is_empty() {
            return None;
        }
        self.messages.push(AiChatEntry {
            role: ChatRole::User,
            markdown: trimmed.clone(),
        });
        self.sent_count += 1;
        let next_h = estimated_transcript_height(&self.messages);
        let prompt = self.prompt.clone();
        let multiline_prompt = self.multiline_prompt.clone();
        let multiline_mode = self.multiline_mode;
        let scroll = self.scroll.clone();
        cx.defer(move |_, ctx| {
            if multiline_mode {
                ctx.update_entity(&multiline_prompt, |st, mctx| {
                    *st = TextAreaState::new("")
                        .with_placeholder("Write a multi-line design brief...")
                        .with_wrap_columns(44);
                    mctx.notify();
                });
            } else {
                ctx.update_entity(&prompt, |st, pctx| {
                    st.set_value("");
                    pctx.notify();
                });
            }
            ctx.update_entity(&scroll, |st, sctx| {
                st.content_size.y = next_h;
                st.scroll_y = st.max_scroll().y;
                sctx.notify();
            });
        });
        cx.notify();
        Some(trimmed)
    }

    /// Clear all transcript messages and reset scroll offset.
    pub fn clear_messages(&mut self, cx: &mut Context<Self>) {
        self.messages.clear();
        self.streaming_progress = None;
        let scroll = self.scroll.clone();
        cx.defer(move |_, ctx| {
            ctx.update_entity(&scroll, |st, sctx| {
                st.content_size.y = 260.0;
                st.scroll_y = 0.0;
                sctx.notify();
            });
        });
        cx.notify();
    }
}

impl Render for AiChatKitPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let pad = theme.density.padding_x();
        let gap = theme.density.gap();
        let this_send = cx.entity();
        let this_clear = cx.entity();
        let this_mode = cx.entity();

        let mut transcript = v_flex().w_full().gap(8.0);
        for (idx, entry) in self.messages.iter().enumerate() {
            let is_user = matches!(entry.role, ChatRole::User);
            let badge_label = if is_user { "You" } else { "Assistant" };
            let badge_variant = if is_user {
                BadgeVariant::Accent
            } else {
                BadgeVariant::Default
            };
            let bubble_bg = if is_user {
                theme.surface_elevated
            } else {
                theme.surface
            };
            transcript = transcript.child(
                v_flex()
                    .id(("op-kit-chat-msg", idx))
                    .w_full()
                    .p(8.0)
                    .gap(4.0)
                    .bg(bubble_bg)
                    .border_1()
                    .border_color(if is_user { theme.accent } else { theme.border })
                    .rounded(theme.radius_md)
                    .child(
                        Badge::new(("op-kit-chat-role", idx), badge_label)
                            .variant(badge_variant)
                            .theme(theme),
                    )
                    .child(
                        Markdown::new(("op-kit-chat-md", idx), entry.markdown.clone()).theme(theme),
                    ),
            );
        }

        let status_badge = if self.streaming_progress.is_some() {
            Badge::new("op-kit-chat-status-badge", "Streaming")
                .variant(BadgeVariant::Accent)
                .theme(theme)
        } else {
            Badge::new("op-kit-chat-status-badge", "Ready")
                .variant(BadgeVariant::Success)
                .theme(theme)
        };

        let composer: AnyElement = if self.multiline_mode {
            TextArea::new("op-kit-chat-textarea", self.multiline_prompt.clone())
                .height(84.0)
                .label("Multiline Prompt")
                .theme(theme)
                .into_any_element()
        } else {
            Input::new("op-kit-chat-input", self.prompt.clone())
                .label("Prompt")
                .theme(theme)
                .into_any_element()
        };

        let mut root = v_flex()
            .id("op-kit-ai-chat-panel")
            .size_full()
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .p(pad)
            .gap(gap)
            .a11y_role(Role::Region)
            .a11y_label("AI Chat Panel")
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(gap)
                    .child(
                        h_flex()
                            .items_center()
                            .gap(6.0)
                            .child(
                                text("AI Chat")
                                    .color(theme.text_primary)
                                    .size(theme.density.font_size() + 1.0)
                                    .weight(600),
                            )
                            .child(status_badge),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap(4.0)
                            .child(
                                Button::new(
                                    "op-kit-chat-mode",
                                    if self.multiline_mode {
                                        "Single"
                                    } else {
                                        "Multi"
                                    },
                                )
                                .ghost()
                                .size(ButtonSize::Sm)
                                .theme(theme)
                                .on_click(move |_, app| {
                                    this_mode
                                        .update(app, |panel, pctx| panel.toggle_multiline(pctx));
                                }),
                            )
                            .child(
                                Button::new("op-kit-chat-clear", "Clear")
                                    .ghost()
                                    .size(ButtonSize::Sm)
                                    .theme(theme)
                                    .on_click(move |_, app| {
                                        this_clear
                                            .update(app, |panel, pctx| panel.clear_messages(pctx));
                                    }),
                            ),
                    ),
            )
            .child(
                Combobox::new("op-kit-chat-model", self.model_selector.clone())
                    .placeholder("Select model...")
                    .theme(theme),
            )
            .child(Separator::horizontal("op-kit-chat-divider").theme(theme))
            .child(
                ScrollArea::new("op-kit-chat-scroll", self.scroll.clone(), transcript).theme(theme),
            );

        if let Some(ratio) = self.streaming_progress {
            root = root.child(
                Progress::new("op-kit-chat-progress", ratio)
                    .label("Generation Progress")
                    .width(240.0)
                    .height(6.0)
                    .theme(theme),
            );
        }

        root.child(
            h_flex()
                .w_full()
                .gap(gap)
                .items_center()
                .child(div().flex_1().child(composer))
                .child(
                    Button::new("op-kit-chat-send", "Send")
                        .primary()
                        .theme(theme)
                        .on_click(move |_, app| {
                            this_send.update(app, |panel, pctx| {
                                let _ = panel.submit_prompt(pctx);
                            });
                        }),
                ),
        )
    }
}

fn estimated_transcript_height(messages: &[AiChatEntry]) -> f32 {
    let total: f32 = messages
        .iter()
        .map(|m| {
            let lines = m.markdown.lines().count().max(1) as f32;
            44.0 + lines * 22.0
        })
        .sum();
    total.max(260.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Density, Theme as EditorTheme};
    use jian_ui::TestAppContext;
    use op_editor_core::agent_settings::AgentProvider;
    use op_editor_core::chat::ModelEntry;

    #[test]
    fn ai_chat_kit_panel_renders_badge_combobox_progress_and_textarea_mode() {
        let mut editor = EditorState::sample();
        editor.chat.available_models = vec![
            ModelEntry {
                value: "claude-sonnet".into(),
                display_name: "Claude Sonnet".into(),
                provider: AgentProvider::ClaudeCode,
                builtin_provider_id: None,
                builtin_provider_display_name: None,
                hosted: None,
            },
            ModelEntry {
                value: "gpt-5".into(),
                display_name: "GPT-5".into(),
                provider: AgentProvider::CodexCli,
                builtin_provider_id: None,
                builtin_provider_display_name: None,
                hosted: None,
            },
        ];
        editor.chat.selected_model = 1;
        let kit_theme = EditorTheme::dark().to_jian_kit_theme(Density::Default, false);

        let mut cx = TestAppContext::new(420.0, 620.0);
        let panel = cx.new_entity(|ctx| AiChatKitPanel::from_editor(&editor, kit_theme, ctx));
        cx.update_entity(&panel, |p, pctx| {
            p.set_streaming_progress(Some(0.65), pctx);
        });
        let snap = cx.render_view(&panel).expect("render enriched panel");

        assert!(snap.bounds("op-kit-chat-status-badge").is_some());
        assert!(snap.bounds("op-kit-chat-model").is_some());
        assert!(snap.bounds("op-kit-chat-divider").is_some());
        assert!(snap.bounds("op-kit-chat-progress").is_some());
        assert_eq!(
            panel.read(&cx.app).selected_model_id(&cx.app).as_deref(),
            Some("gpt-5")
        );

        // Toggle into multi-line TextArea composer and submit.
        cx.update_entity(&panel, |p, pctx| p.toggle_multiline(pctx));
        let ta = cx.read_entity(&panel, |p| p.multiline_prompt.clone());
        cx.update_entity(&ta, |st, tctx| {
            st.insert_str("Line one\nLine two");
            tctx.notify();
        });
        let snap2 = cx.render_frame().expect("render multiline panel");
        assert!(snap2.bounds("op-kit-chat-textarea").is_some());

        let submitted = cx.update_entity(&panel, |p, pctx| p.submit_prompt(pctx));
        assert_eq!(submitted.as_deref(), Some("Line one\nLine two"));
    }
}

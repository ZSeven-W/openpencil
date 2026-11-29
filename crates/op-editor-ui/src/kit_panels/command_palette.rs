//! OpenPencil Command Palette modal overlay built on [`jian_kit::{Dialog, Combobox}`].

use jian_kit::prelude::*;
use jian_ui::prelude::*;

use super::host_mount::{KitShellIntent, KitShellIntentQueue};
use super::{KitPanelError, KitPanelResult};

/// One searchable command entry exposed inside [`CommandPaletteOverlay`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandEntry {
    pub id: String,
    pub label: String,
    pub shortcut: Option<String>,
}

impl CommandEntry {
    pub fn new(id: impl Into<String>, label: impl Into<String>, shortcut: Option<&str>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shortcut: shortcut.map(str::to_owned),
        }
    }
}

/// Modal command palette built on `jian_kit::Dialog` (Portal + focus trap +
/// AccessKit `Role::Dialog`) and `jian_kit::Combobox` (searchable command list).
pub struct CommandPaletteOverlay {
    pub theme: Theme,
    pub open: bool,
    pub combobox: Entity<SelectState>,
    pub dialog_focus: FocusHandle,
    pub executed_commands: Vec<String>,
    commands: Vec<CommandEntry>,
    intents: Option<KitShellIntentQueue>,
}

impl CommandPaletteOverlay {
    /// Construct a command palette populated with canonical OpenPencil actions.
    pub fn with_default_commands(theme: Theme, cx: &mut Context<Self>) -> Self {
        Self::new(
            vec![
                CommandEntry::new("insert-frame", "Insert Frame", Some("F")),
                CommandEntry::new("insert-text", "Insert Text Layer", Some("T")),
                CommandEntry::new("zoom-to-fit", "Zoom to Fit", Some("Shift+1")),
                CommandEntry::new("export-png", "Export PNG", Some("Cmd+E")),
                CommandEntry::new("export-pdf", "Export Vector PDF", Some("Cmd+Shift+E")),
                CommandEntry::new("toggle-high-contrast", "Toggle High Contrast", None),
            ],
            theme,
            cx,
        )
    }

    /// Construct a command palette from a custom command registry.
    pub fn new(commands: Vec<CommandEntry>, theme: Theme, cx: &mut Context<Self>) -> Self {
        let options = commands
            .iter()
            .map(|cmd| {
                let display = match cmd.shortcut.as_deref() {
                    Some(sc) => format!("{} ({sc})", cmd.label),
                    None => cmd.label.clone(),
                };
                SelectOption::new(cmd.id.clone(), display)
            })
            .collect();
        let combobox = cx.new_entity(|_| {
            let mut st = SelectState::new(options);
            let _ = st.select_index(0);
            st
        });
        Self {
            theme,
            open: false,
            combobox,
            dialog_focus: FocusHandle::new(),
            executed_commands: Vec::new(),
            commands,
            intents: None,
        }
    }

    /// Attach a [`KitShellIntentQueue`] so executing a command via button click
    /// or keyboard shortcut emits [`KitShellIntent::ExecuteCommand`] to the host.
    pub fn with_intents(mut self, intents: Option<KitShellIntentQueue>) -> Self {
        self.intents = intents;
        self
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.open = true;
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        cx.notify();
    }

    /// Filter the combobox by `query` and highlight the top match.
    pub fn set_query(&mut self, query: impl Into<String>, cx: &mut Context<Self>) {
        let query = query.into();
        let combobox = self.combobox.clone();
        cx.update_entity(&combobox, |st, cctx| {
            st.set_query(query);
            st.set_open(true);
            cctx.notify();
        });
        cx.notify();
    }

    /// Select a command by its identifier, returning [`KitPanelError::UnknownCommand`]
    /// if absent.
    pub fn select_command(
        &mut self,
        command_id: &str,
        cx: &mut Context<Self>,
    ) -> KitPanelResult<()> {
        let idx = self
            .commands
            .iter()
            .position(|c| c.id == command_id)
            .ok_or_else(|| KitPanelError::UnknownCommand(command_id.to_owned()))?;
        let combobox = self.combobox.clone();
        cx.update_entity(&combobox, |st, cctx| {
            let res = st.select_index(idx);
            cctx.notify();
            res
        })?;
        cx.notify();
        Ok(())
    }

    /// Execute the currently selected command and close the palette.
    pub fn execute_selected(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let selected_id = self
            .combobox
            .read(cx.app())
            .selected()
            .map(|opt| opt.value.clone())?;
        self.executed_commands.push(selected_id.clone());
        if let Some(intents) = &self.intents {
            intents
                .borrow_mut()
                .push(KitShellIntent::ExecuteCommand(selected_id.clone()));
        }
        self.open = false;
        cx.notify();
        Some(selected_id)
    }
}

impl Render for CommandPaletteOverlay {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let this_dismiss = cx.entity();
        let this_run = cx.entity();
        let this_cancel = cx.entity();

        Dialog::new("op-kit-command-palette", self.open, "Command Palette")
            .size(460.0, 220.0)
            .focus_handle(&self.dialog_focus)
            .theme(theme)
            .body(
                v_flex()
                    .w_full()
                    .gap(theme.density.gap())
                    .child(
                        text("Search and execute OpenPencil actions:")
                            .size(theme.density.font_size())
                            .color(theme.text_secondary),
                    )
                    .child(
                        Combobox::new("op-kit-command-combobox", self.combobox.clone())
                            .placeholder("Type a command...")
                            .menu_bounds(Rect::xywh(340.0, 360.0, 380.0, 180.0))
                            .theme(theme),
                    ),
            )
            .footer(
                h_flex()
                    .gap(theme.density.gap())
                    .child(
                        Button::new("op-kit-command-cancel", "Cancel")
                            .outline()
                            .theme(theme)
                            .on_click(move |_, app| {
                                this_cancel.update(app, |p, ctx| p.close(ctx));
                            }),
                    )
                    .child(
                        Button::new("op-kit-command-run", "Run Command")
                            .primary()
                            .theme(theme)
                            .on_click(move |_, app| {
                                this_run.update(app, |p, ctx| {
                                    let _ = p.execute_selected(ctx);
                                });
                            }),
                    ),
            )
            .on_dismiss(move |_, app| {
                this_dismiss.update(app, |p, ctx| p.close(ctx));
            })
    }
}

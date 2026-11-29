//! Shell-core-side derivations over `op_editor_core::EditorUiState`.
//!
//! shell-core's `Document` carried `theme()` + `t()` accessors that the
//! widgets relied on. `EditorState` deliberately has no widget-layer
//! concerns, so the same two derivations live here as free functions
//! over the narrowest sub-struct that carries the inputs —
//! `EditorUiState` (which resolves the user theme plus any transient host
//! override, and holds `locale`).
//!
//! Widgets that were ported off `Document` onto `EditorState` call
//! these instead of the old `doc.theme()` / `doc.t(key)`.

use crate::density::Density;
use crate::theme::Theme;
use op_editor_core::editor_ui_state::{EditorUiState, ThemeMode};

/// Resolve the active adaptive [`Density`] tier from [`EditorUiState`].
pub fn density_for(ui: &EditorUiState) -> Density {
    Density::from_editor_ui(ui)
}

/// Resolve the active editor [`Theme`] with optional OS high-contrast mode.
pub fn theme_for_with_contrast(ui: &EditorUiState, high_contrast: bool) -> Theme {
    let mode = ui.effective_theme_mode();
    if high_contrast {
        return Theme::for_mode(mode, true);
    }
    theme_for(ui)
}

/// Resolve the active editor [`Theme`] from the UI theme mode.
/// Mirrors the old `Document::theme()`.
pub fn theme_for(ui: &EditorUiState) -> Theme {
    let mode = ui.effective_theme_mode();
    let theme = match mode {
        ThemeMode::Dark => Theme::dark(),
        ThemeMode::Light => Theme::light(),
    };
    if !ui.workspace.active {
        return theme;
    }
    // Normal mode: the editor chrome that shows inside the generation
    // workspace (the Agent conversation, its input, its menus) sits
    // beside Studio surfaces, and the editor's own dark is a neutral
    // grey while Studio's is a cool slate — the seam between them is
    // visible on one screen. Retint the surfaces to the Studio tones
    // and leave every other token, and the professional editor's theme,
    // exactly as they are.
    let studio = crate::widgets::home_surface::StudioPalette::for_mode(mode);
    Theme {
        background: studio.panel,
        card: studio.panel,
        popover: studio.raised,
        border: studio.line,
        input: studio.surface_input,
        foreground: studio.ink,
        card_foreground: studio.ink,
        popover_foreground: studio.ink,
        muted_foreground: studio.muted,
        canvas_surface: studio.canvas,
        ..theme
    }
}

/// Translate a chrome string key against the active UI locale.
/// Mirrors the old `Document::t()`.
pub fn translate(ui: &EditorUiState, key: &'static str) -> &'static str {
    crate::i18n::translate(ui.effective_locale(), key)
}

/// Map an `op_editor_core::ExportFormat` onto the widget-layer
/// `widgets::export_dialog::ExportFormat`. Variant-identical.
pub fn doc_export_format(
    f: op_editor_core::ExportFormat,
) -> crate::widgets::export_dialog::ExportFormat {
    use crate::widgets::export_dialog::ExportFormat as D;
    use op_editor_core::ExportFormat as O;
    match f {
        O::Png => D::Png,
        O::Jpeg => D::Jpeg,
        O::Webp => D::Webp,
        O::Svg => D::Svg,
        O::Pdf => D::Pdf,
    }
}

// ── Widget-layer → canonical reverse converters ───────────────────
//
// The host feeds widget hit-test results back into `EditorState`'s
// `editor_ui_state`. Most widget hit-tests already emit canonical
// `op_editor_core` types (`Tool`, `AlignAction`, `PropertyFocus`, …)
// so no conversion is needed. The remaining widget-local enums below
// still need a one-arm-per-variant bridge into canonical state fields.

/// Map the widget-layer `widgets::toolbar::ToolbarAction` onto the
/// canonical `op_editor_core::ToolbarAction`. Variant-identical;
/// bridges the toolbar hover state.
pub fn toolbar_action(a: crate::widgets::toolbar::ToolbarAction) -> op_editor_core::ToolbarAction {
    use crate::widgets::toolbar::ToolbarAction as W;
    use op_editor_core::ToolbarAction as O;
    match a {
        W::Undo => O::Undo,
        W::Redo => O::Redo,
        W::ToggleVariablesPanel => O::ToggleVariablesPanel,
        W::ToggleDesignPanel => O::ToggleDesignPanel,
        W::ToggleComments => O::ToggleComments,
    }
}

/// Map a widget-layer `ToolbarHit` onto the canonical
/// `op_editor_core::ToolbarHover` so the host can store the
/// hovered item on `EditorUiState.toolbar_hover`.
pub fn toolbar_hover(hit: crate::widgets::toolbar::ToolbarHit) -> op_editor_core::ToolbarHover {
    use crate::widgets::toolbar::ToolbarHit as W;
    use op_editor_core::ToolbarHover as O;
    match hit {
        W::Tool(t) => O::Tool(t),
        W::Action(a) => O::Action(toolbar_action(a)),
        W::ToggleShapePicker => O::ShapeSlot,
    }
}

/// Map a widget-layer `FigmaImportHit` onto the canonical
/// `op_editor_core::FigmaImportButton` — `Some` for the two hoverable
/// targets, `None` for outside / dead-space hits.
pub fn figma_import_button(
    hit: crate::widgets::figma_import::FigmaImportHit,
) -> Option<op_editor_core::FigmaImportButton> {
    use crate::widgets::figma_import::FigmaImportHit as W;
    use op_editor_core::FigmaImportButton as O;
    match hit {
        W::Close => Some(O::Close),
        W::DropZone => Some(O::DropZone),
        W::Page(index) => Some(O::Page(index)),
        W::ImportAll => Some(O::ImportAll),
        W::Outside | W::Inside => None,
    }
}

/// Map a widget-layer `LoginModalHit` onto the canonical
/// `op_editor_core::LoginModalButton` for hover/press state.
pub fn login_modal_button(
    hit: crate::widgets::login_modal::LoginModalHit,
) -> Option<op_editor_core::LoginModalButton> {
    use crate::widgets::login_modal::LoginModalHit as W;
    use op_editor_core::LoginModalButton as O;
    match hit {
        W::Close => Some(O::Close),
        W::SignIn => Some(O::SignIn),
        W::Outside | W::Inside => None,
    }
}

/// Map a widget-layer `AgentSettingsHit` onto the canonical
/// `op_editor_core::AgentSettingsButton` for shared pressed feedback.
pub fn agent_settings_button(
    hit: crate::widgets::agent_settings_panel::AgentSettingsHit,
) -> Option<op_editor_core::AgentSettingsButton> {
    use crate::widgets::agent_settings_panel::AgentSettingsHit as W;
    use op_editor_core::AgentSettingsButton as O;
    match hit {
        W::Close => Some(O::Close),
        W::AddProvider => Some(O::AddProvider),
        W::AddAcpAgent => Some(O::AddAcpAgent),
        W::EditBuiltinAgent(index) => Some(O::BuiltinEdit(index)),
        W::RemoveBuiltinAgent(index) => Some(O::BuiltinRemove(index)),
        W::SaveBuiltinAgentDraft => Some(O::BuiltinSaveDraft),
        W::CancelBuiltinAgentDraft => Some(O::BuiltinCancelDraft),
        W::EditAcpAgent(index) => Some(O::AcpEdit(index)),
        W::RemoveAcpAgent(index) => Some(O::AcpRemove(index)),
        W::ToggleAcpConnected(index) => Some(O::AcpConnection(index)),
        W::SaveAcpAgentDraft => Some(O::AcpSaveDraft),
        W::CancelAcpAgentDraft => Some(O::AcpCancelDraft),
        W::ToggleMcpServer => Some(O::McpServer),
        W::CopyMcpClientConfig => Some(O::McpClientConfigCopy),
        W::TestImageSearch => Some(O::ImageSearchTest),
        W::AddGenConfig => Some(O::ImageGenAdd),
        W::ToggleGenConfigEditor(index) => Some(O::ImageProfileHeader(index)),
        W::RemoveGenConfig(index) => Some(O::ImageProfileRemove(index)),
        W::ToggleGenProviderMenu(index) => Some(O::ImageProfileProvider(index)),
        W::SelectGenProvider { index, provider } => {
            Some(O::ImageProviderOption { index, provider })
        }
        W::TestGenConfig(index) => Some(O::ImageProfileTest(index)),
        _ => None,
    }
}

/// Map a widget-layer `ExportDialogHit` onto the canonical
/// `op_editor_core::ExportDialogButton` for the modal export dialog's
/// hover wash. The `Format` arm reuses [`export_format`] to canonicalise
/// the widget `ExportFormat`.
/// Map a missing-fonts modal hit onto the hoverable-control enum —
/// `Some` for the per-row choose-file buttons and the dismiss action.
pub fn missing_fonts_button(
    hit: crate::widgets::missing_fonts_panel::MissingFontsHit,
) -> Option<op_editor_core::missing_fonts::MissingFontsHover> {
    use crate::widgets::missing_fonts_panel::MissingFontsHit;
    use op_editor_core::missing_fonts::MissingFontsHover;
    match hit {
        MissingFontsHit::ChooseFont(row) => Some(MissingFontsHover::ChooseFile(row)),
        MissingFontsHit::Dismiss => Some(MissingFontsHover::Dismiss),
        MissingFontsHit::SelectFont(_)
        | MissingFontsHit::ImportFont(_)
        | MissingFontsHit::ClosePicker
        | MissingFontsHit::PickerInside
        | MissingFontsHit::Inside
        | MissingFontsHit::Outside => None,
    }
}

pub fn export_dialog_button(
    hit: crate::widgets::export_dialog::ExportDialogHit,
) -> op_editor_core::ExportDialogButton {
    use crate::widgets::export_dialog::ExportDialogHit as W;
    use op_editor_core::ExportDialogButton as O;
    match hit {
        W::Format(f) => O::Format(export_format(f)),
        W::Scale(s) => O::Scale(s),
        W::MotionFormat(format) => O::MotionFormat(format),
        W::PreviousClip => O::PreviousClip,
        W::NextClip => O::NextClip,
        W::FrameRate(fps) => O::FrameRate(fps),
        W::MotionDuration => O::MotionDuration,
        W::RepeatMotion => O::RepeatMotion,
        W::MotionBackground(background) => O::MotionBackground(background),
        W::ReducedMotion => O::ReducedMotion,
        W::Cancel => O::Cancel,
        W::Export => O::Export,
    }
}

/// Map a widget-layer `GitPanelHit` onto the canonical
/// `op_editor_core::GitButton` — `Some` only for the plain action
/// buttons that take a hover wash, `None` for inputs / rows / branch
/// trigger / popover-dismiss. Stored on `GitPanelState.button_hover`.
pub fn git_button_hover(
    hit: crate::widgets::git_panel::GitPanelHit,
) -> Option<op_editor_core::GitButton> {
    use crate::widgets::git_panel::GitPanelHit as W;
    use op_editor_core::GitButton as O;
    match hit {
        W::Pull => Some(O::Pull),
        W::Push => Some(O::Push),
        W::Overflow => Some(O::Overflow),
        W::Commit => Some(O::Commit),
        W::CommitMilestone => Some(O::CommitMilestone),
        W::Refresh => Some(O::Refresh),
        W::CloseDiff => Some(O::CloseDiff),
        W::DiffScrollUp => Some(O::DiffScrollUp),
        W::DiffScrollDown => Some(O::DiffScrollDown),
        W::DiffScrollLeft => Some(O::DiffScrollLeft),
        W::DiffScrollRight => Some(O::DiffScrollRight),
        W::SwitchBranch(i) => Some(O::SwitchBranch(i)),
        W::MergeBranch(i) => Some(O::MergeBranch(i)),
        W::ShowWorkingDiff => Some(O::ShowWorkingDiff),
        W::ShowCommitDiff(i) => Some(O::ShowCommitDiff(i)),
        W::RestoreCommit(i) => Some(O::RestoreCommit(i)),
        W::CopyCommitHash(i) => Some(O::CopyCommitHash(i)),
        W::ShowFileDiff(i) => Some(O::ShowFileDiff(i)),
        W::ToggleStageFile(i) => Some(O::ToggleStageFile(i)),
        W::ShowChangedFileDiff(i) => Some(O::ShowChangedFileDiff(i)),
        W::StageHunk(i) => Some(O::StageHunk(i)),
        W::AbortMerge => Some(O::AbortMerge),
        W::CompleteMerge => Some(O::CompleteMerge),
        W::MergeChoiceOurs(i) => Some(O::MergeChoiceOurs(i)),
        W::MergeChoiceTheirs(i) => Some(O::MergeChoiceTheirs(i)),
        W::ApplyMergeResolution => Some(O::ApplyMergeResolution),
        W::CancelMergeResolution => Some(O::CancelMergeResolution),
        W::BranchCreateMode => Some(O::BranchCreateMode),
        W::BranchMergeMode => Some(O::BranchMergeMode),
        W::BranchCreateSubmit => Some(O::BranchCreateSubmit),
        W::BranchPickerCancel => Some(O::BranchPickerCancel),
        W::OverflowRemoteSettings => Some(O::OverflowRemoteSettings),
        W::OverflowSshKeys => Some(O::OverflowSshKeys),
        W::OverflowSwitchTracked => Some(O::OverflowSwitchTracked),
        W::OverflowClearAuthor => Some(O::OverflowClearAuthor),
        W::OverflowCloseRepo => Some(O::OverflowCloseRepo),
        W::OverflowBack => Some(O::OverflowBack),
        W::TrackedPickerBind => Some(O::TrackedPickerBind),
        W::TrackedPickerBindOpen => Some(O::TrackedPickerBindOpen),
        W::TrackedPickerBack => Some(O::TrackedPickerBack),
        W::FetchRemote => Some(O::FetchRemote),
        W::SetRemote => Some(O::SetRemote),
        W::SetupSshAuth => Some(O::SetupSshAuth),
        W::SetHttpsAuth => Some(O::SetHttpsAuth),
        W::AuthorSave => Some(O::AuthorSave),
        W::AuthorCancel => Some(O::AuthorCancel),
        W::SshGenerateKey => Some(O::SshGenerateKey),
        W::SshImportKey => Some(O::SshImportKey),
        W::CloneDestPick => Some(O::CloneDestPick),
        W::CloneSubmit => Some(O::CloneSubmit),
        W::CloneCancel => Some(O::CloneCancel),
        // Inputs, popover-dismiss, branch trigger, empty cards (own state)
        // → no wash.
        _ => None,
    }
}

/// Map a widget-layer `AIChatHit` onto the canonical
/// `op_editor_core::ChatHeaderButton` — `Some` only for the three bare
/// header buttons that need a hover wash, `None` for every other chat
/// hit (input, send, chips, rows, drag handle, resize). Stored on
/// `EditorUiState.chat_header_hover`.
pub fn chat_header_hover(
    hit: &crate::widgets::AIChatHit,
) -> Option<op_editor_core::ChatHeaderButton> {
    use crate::widgets::AIChatHit as W;
    use op_editor_core::ChatHeaderButton as O;
    match hit {
        W::ToggleCollapse => Some(O::ToggleCollapse),
        W::ToggleMaximize => Some(O::ToggleMaximize),
        W::NewChat => Some(O::NewChat),
        _ => None,
    }
}

/// Map a widget-layer `TopBarHit` onto the canonical
/// `op_editor_core::TopBarButton` so the host can store the hovered
/// top-bar chrome button on `EditorUiState.topbar_button_hover`.
pub fn topbar_button_hover(
    hit: crate::widgets::top_bar::TopBarHit,
) -> op_editor_core::TopBarButton {
    use crate::widgets::top_bar::TopBarHit as W;
    use op_editor_core::TopBarButton as O;
    match hit {
        W::ToggleSidebar => O::ToggleSidebar,
        W::ToggleFileMenu => O::ToggleFileMenu,
        W::OpenImportMenu => O::OpenImportMenu,
        W::Home => O::Home,
        W::ToggleTheme => O::ToggleTheme,
        W::ToggleLocale => O::ToggleLocale,
        W::OpenExportMenu => O::OpenExportMenu,
        W::OpenAssetCenter => O::OpenAssetCenter,
        W::OpenAgentSettings => O::OpenAgentSettings,
        W::Collaboration => O::OpenCollaboration,
        W::ToggleGitPanel => O::ToggleGitPanel,
        W::ToggleFullscreen => O::ToggleFullscreen,
        W::TogglePreview => O::TogglePreview,
        W::ReplayMotion => O::ReplayMotion,
        W::Account => O::OpenAccount,
    }
}

/// Map the widget-layer `widgets::export_dialog::ExportFormat` onto
/// the canonical `op_editor_core::ExportFormat`. Reverse of
/// [`doc_export_format`].
pub fn export_format(
    f: crate::widgets::export_dialog::ExportFormat,
) -> op_editor_core::ExportFormat {
    use crate::widgets::export_dialog::ExportFormat as W;
    use op_editor_core::ExportFormat as O;
    match f {
        W::Png => O::Png,
        W::Jpeg => O::Jpeg,
        W::Webp => O::Webp,
        W::Svg => O::Svg,
        W::Pdf => O::Pdf,
    }
}

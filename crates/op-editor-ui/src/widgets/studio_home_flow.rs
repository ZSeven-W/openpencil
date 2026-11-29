//! Shared Studio Home press, hover, quick-start draft, and website-import
//! transitions for native and web hosts.
//!
//! Single-sources the Home surface hit-test, segment/example prompt switching,
//! card hover animation stamping, account entry routing, template-draft
//! workspace launch, refine-chat preparation, and imported-site workspace
//! activation.

use op_editor_core::preview_slideshow::active_page_boards;
use op_editor_core::scene_template_catalog::scene_template_by_id;
use op_editor_core::{
    AgentSettingsTab, AppPages, ChatMessage, EditorState, HomeDevice, HomeFamily, HomeHit,
    HomeSendMode, InfoKind, LaunchRoute, NodeId, QualityReport, SelectionState, SiteImportSummary,
    SlideRatio, Tool,
};

use crate::widgets::home_surface::HomeInputGeometry;
use crate::widgets::HomeSurface;
use crate::Point2D;

/// Follow-up host action needed after [`apply_home_hit_shared`] handles all
/// pure `EditorState` transitions for a [`HomeHit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeHitFollowup {
    /// Fully handled by [`apply_home_hit_shared`].
    Handled,
    /// Sheet input was pressed and caret updated; touch hosts may reveal
    /// the composer above the software keyboard.
    SheetFocused,
    /// Return from Home takeover back to the live workspace/reader.
    BackToWorkspace,
    /// Open the current work (reader on phone, workspace/canvas on desktop).
    WorksCurrent,
    /// Open recent document at `index` from the Works page.
    WorksRecent(usize),
    /// Open recent document at `index` from the Home recents list.
    Recent(usize),
    /// Switch to the professional canvas.
    Professional,
    /// Toggle the chat model picker or connect card.
    ModelChip,
    /// Run the Home Send action (`Start` / `UseExample` / `ImportSite` / `Connect`).
    Send,
    /// Queue a new blank canvas file action.
    NewCanvas,
    /// Open account menu or login modal.
    Account,
    /// Queue open-file dialog action.
    OpenFile,
    /// Trigger brand reference link action (desktop only).
    ReferenceLink,
}

/// Probe `HomeSurface` for a press at `point`, clearing `key_focus` if asked
/// and resolving the sheet byte offset when the hit is [`HomeHit::Sheet`].
/// Returns `None` if `HomeSurface` is unavailable.
pub fn probe_home_press(
    state: &mut EditorState,
    cached_geom: Option<&HomeInputGeometry>,
    viewport_width: f32,
    viewport_height: f32,
    point: Point2D,
    now_ms: u64,
    clear_key_focus: bool,
) -> Option<(Option<HomeHit>, Option<usize>)> {
    if clear_key_focus {
        state.editor_ui.home.key_focus = None;
    }
    let home = HomeSurface::for_editor_at(state, now_ms)?;
    let hit = home.hit_test(viewport_width, viewport_height, point);
    let input_offset = matches!(hit, Some(HomeHit::Sheet)).then(|| {
        cached_geom
            .and_then(|geometry| {
                geometry.byte_offset_at(&home, viewport_width, viewport_height, point)
            })
            .or_else(|| home.input_offset_at(viewport_width, viewport_height, point))
            .unwrap_or(home.state.input.caret())
    });
    Some((hit, input_offset))
}

/// Handle a miss (press outside any interactive Home hit): blur composer and
/// close the `更多` popover if open. Returns whether the host should repaint.
pub fn apply_home_miss(state: &mut EditorState) -> bool {
    state.editor_ui.home.composer_focused = false;
    if state.editor_ui.home.more_open {
        state.editor_ui.home.more_open = false;
        return true;
    }
    false
}

/// Apply common Home press bookkeeping (`pressed`, `composer_focused`, closing
/// `more_open`) and all host-agnostic [`HomeHit`] state transitions.
pub fn apply_home_hit_shared(
    state: &mut EditorState,
    hit: HomeHit,
    input_offset: Option<usize>,
    now_ms: u64,
    respect_variants_unavailable: bool,
) -> HomeHitFollowup {
    {
        let home = &mut state.editor_ui.home;
        home.pressed = Some(hit);
        home.composer_focused = matches!(hit, HomeHit::Sheet);
        if home.more_open && !matches!(hit, HomeHit::More | HomeHit::MoreItem(_)) {
            home.more_open = false;
        }
    }
    match hit {
        HomeHit::References | HomeHit::ReferenceRemove(_) | HomeHit::ReferencesClose => {
            state.apply_home_reference_action(hit);
            HomeHitFollowup::Handled
        }
        HomeHit::Sheet => {
            let caret = input_offset.unwrap_or(state.editor_ui.home.input.caret());
            state.editor_ui.home.set_caret(caret, now_ms);
            HomeHitFollowup::SheetFocused
        }
        HomeHit::Tab(family) | HomeHit::MoreItem(family) => {
            state.editor_ui.home.set_task(family, now_ms);
            HomeHitFollowup::Handled
        }
        HomeHit::More => {
            let open = !state.editor_ui.home.more_open;
            state.editor_ui.home.more_open = open;
            HomeHitFollowup::Handled
        }
        HomeHit::Segment(index) => {
            apply_home_segment(state, index.into(), now_ms);
            HomeHitFollowup::Handled
        }
        HomeHit::Attachment => {
            state.chat.pending_attachment_pick = true;
            HomeHitFollowup::Handled
        }
        HomeHit::UseExample => {
            if let Some(example) = home_example_prompt(state, now_ms, None) {
                state.editor_ui.home.use_example(&example);
            }
            HomeHitFollowup::Handled
        }
        HomeHit::BackToWorkspace => HomeHitFollowup::BackToWorkspace,
        HomeHit::ReplaceKeep => {
            state.editor_ui.home.keep_draft();
            HomeHitFollowup::Handled
        }
        HomeHit::ReplaceConfirm => {
            if let Some(example) = home_example_prompt(state, now_ms, None) {
                state.editor_ui.home.confirm_replace_example(&example);
            }
            HomeHitFollowup::Handled
        }
        HomeHit::ExploreCard(family) => {
            if let Some(example) = home_example_prompt(state, now_ms, Some(family)) {
                let home = &mut state.editor_ui.home;
                home.set_task(family, now_ms);
                home.use_example(&example);
            }
            HomeHitFollowup::Handled
        }
        HomeHit::Professional => HomeHitFollowup::Professional,
        HomeHit::ModeNormal | HomeHit::Figma => HomeHitFollowup::Handled,
        HomeHit::NavCreate => {
            let home = &mut state.editor_ui.home;
            home.works_open = false;
            home.scroll_y = 0.0;
            HomeHitFollowup::Handled
        }
        HomeHit::NavProjects => {
            let home = &mut state.editor_ui.home;
            home.works_open = true;
            home.composer_focused = false;
            home.more_open = false;
            HomeHitFollowup::Handled
        }
        HomeHit::WorksCurrent => HomeHitFollowup::WorksCurrent,
        HomeHit::WorksRecent(index) => HomeHitFollowup::WorksRecent(index),
        HomeHit::Recent(index) => HomeHitFollowup::Recent(index),
        HomeHit::NavSettings => {
            state.editor_ui.home.connect_card_open = false;
            state.editor_ui.agent_settings_open = true;
            state.editor_ui.agent_settings.tab = AgentSettingsTab::Agents;
            HomeHitFollowup::Handled
        }
        HomeHit::ModelChip => HomeHitFollowup::ModelChip,
        HomeHit::ConnectFreeTier => {
            state.editor_ui.home.connect_card_open = false;
            if state.editor_ui.account_ui_available {
                state.editor_ui.login_modal_open = true;
                state.editor_ui.login_modal_hover = None;
            }
            HomeHitFollowup::Handled
        }
        HomeHit::ConnectApiKey => {
            crate::widgets::agent_settings_press_focus::open_builtin_setup(state, now_ms);
            HomeHitFollowup::Handled
        }
        HomeHit::ConnectCli => {
            state.editor_ui.home.connect_card_open = false;
            state.editor_ui.agent_settings_open = true;
            state.editor_ui.agent_settings.tab = AgentSettingsTab::Agents;
            HomeHitFollowup::Handled
        }
        HomeHit::ConnectClose => {
            state.editor_ui.home.connect_card_open = false;
            HomeHitFollowup::Handled
        }
        HomeHit::Send => HomeHitFollowup::Send,
        HomeHit::NewCanvas => HomeHitFollowup::NewCanvas,
        HomeHit::ToggleLocale => {
            op_editor_core::host_press_transitions::toggle_locale_picker(&mut state.editor_ui);
            HomeHitFollowup::Handled
        }
        HomeHit::Account => HomeHitFollowup::Account,
        HomeHit::OpenFile => HomeHitFollowup::OpenFile,
        HomeHit::Variants => {
            let home = &mut state.editor_ui.home;
            if !respect_variants_unavailable || !home.variants_unavailable {
                home.variants_on = !home.variants_on;
            }
            HomeHitFollowup::Handled
        }
        HomeHit::ReferenceLink => HomeHitFollowup::ReferenceLink,
        HomeHit::BrandClear => {
            state.editor_ui.home.brand.clear();
            HomeHitFollowup::Handled
        }
    }
}

fn apply_home_segment(state: &mut EditorState, index: usize, now_ms: u64) {
    let old_example = HomeSurface::for_editor(state).map(|s| s.example_prompt().to_string());
    let replace_example = old_example
        .as_deref()
        .is_some_and(|s| !state.editor_ui.home.draft.is_empty() && state.editor_ui.home.draft == s);
    let home = &mut state.editor_ui.home;
    match home.task {
        HomeFamily::AppUi if index >= 2 => home.set_app_pages(if index == 3 {
            AppPages::Multiple
        } else {
            AppPages::Single
        }),
        HomeFamily::AppUi => home.set_device(match index {
            1 => HomeDevice::Desktop,
            _ => HomeDevice::Mobile,
        }),
        HomeFamily::Presentation => home.set_ratio(match index {
            1 => SlideRatio::Classic43,
            _ => SlideRatio::Wide169,
        }),
        HomeFamily::Infographic => home.set_info_kind(match index {
            2 => InfoKind::Comparison,
            1 => InfoKind::Flow,
            _ => InfoKind::Data,
        }),
        _ => {}
    }
    home.art_switched_at_ms = now_ms.max(1);
    if replace_example {
        if let Some(example) =
            HomeSurface::for_editor(state).map(|s| s.example_prompt().to_string())
        {
            state.editor_ui.home.set_draft(example);
        }
    }
}

/// Active (or named) family's example prompt.
pub fn home_example_prompt(
    state: &EditorState,
    now_ms: u64,
    family: Option<HomeFamily>,
) -> Option<String> {
    HomeSurface::for_editor_at(state, now_ms).map(|home| match family {
        Some(f) => home.example_prompt_for(f).to_string(),
        None => home.example_prompt().to_string(),
    })
}

/// Update Home hover bookkeeping and explore-card animation stamps.
/// Returns `None` when Home is not visible or cannot lay out, otherwise
/// `Some(changed)`.
pub fn cursor_move_home(
    state: &mut EditorState,
    viewport_width: f32,
    viewport_height: f32,
    point: Point2D,
    now_ms: u64,
) -> Option<bool> {
    if !state.editor_ui.home.visible {
        return None;
    }
    let home = HomeSurface::for_editor_at(state, now_ms)?;
    let next = home.hit_test(viewport_width, viewport_height, point);
    if state.editor_ui.home.hover == next {
        return Some(false);
    }
    let previous = state.editor_ui.home.hover;
    let card_of = |hit: Option<HomeHit>| match hit {
        Some(HomeHit::ExploreCard(family)) => Some(family),
        _ => None,
    };
    let (from, to) = (card_of(previous), card_of(next));
    if from.is_some() || to.is_some() {
        state.editor_ui.home.stamp_card_hover(from, now_ms);
    }
    state.editor_ui.home.hover = next;
    Some(true)
}

/// Open account menu when signed in, login modal when signed out.
/// Returns whether the account gate is enabled and state was updated.
pub fn open_account_entry(state: &mut EditorState) -> bool {
    if !state.editor_ui.account_ui_available {
        return false;
    }
    if state.editor_ui.account.is_signed_in() {
        state.editor_ui.account_menu_open = true;
        state.editor_ui.account_menu_hover = None;
    } else {
        state.editor_ui.login_modal_open = true;
        state.editor_ui.login_modal_hover = None;
    }
    true
}

/// Query `(HomeSendMode, example_prompt)` from the live [`HomeSurface`].
pub fn home_send_mode_and_example(
    state: &EditorState,
    now_ms: u64,
) -> Option<(HomeSendMode, String)> {
    let home = HomeSurface::for_editor_at(state, now_ms)?;
    Some((home.send_mode(), home.example_prompt().to_string()))
}

/// Whether the Home draft currently holds the unchanged example (or nothing).
pub fn home_draft_uses_example(state: &EditorState, now_ms: u64) -> bool {
    HomeSurface::for_editor_at(state, now_ms)
        .is_some_and(|home| home.state.draft_uses_example(home.example_prompt()))
}

/// Transition `state` from Home into the generation workspace for an adopted
/// template draft. Returns `(refine_now, brief)`.
pub fn enter_workspace_for_template_draft(
    state: &mut EditorState,
    template_id: &'static str,
    now_ms: u64,
) -> (bool, String) {
    let family = state.editor_ui.home.task;
    let brief = state.editor_ui.home.draft.trim().to_string();
    let options = state.editor_ui.home.task_draft().clone();
    let previous_tool = Some(state.tool);
    state.editor_ui.open_workspace_for_generation(
        family,
        brief.clone(),
        options,
        0,
        now_ms,
        previous_tool,
    );
    state.tool = Tool::Hand;
    state.editor_ui.home.hide();
    let refine_now = state.has_usable_chat_agent();
    state
        .editor_ui
        .workspace
        .adopt_template_draft(template_id, refine_now);
    (refine_now, brief)
}

/// Prepare selection and chat input for an in-place refine of the workspace's
/// template draft. Returns the user-visible `brief` if ready to send.
pub fn prepare_draft_refine_chat(state: &mut EditorState, now_ms: u64) -> Option<String> {
    let workspace = &state.editor_ui.workspace;
    if !workspace.active || workspace.draft_template.is_none() {
        return None;
    }
    let family = workspace.family;
    let brief = workspace.brief.trim().to_string();
    let boards = active_page_boards(state);
    let anchor = boards.last().cloned()?;
    state.selection = SelectionState {
        anchor: NodeId::new(anchor),
        set: boards.into_iter().map(NodeId::new).collect(),
    };
    state.editor_ui.workspace.begin_draft_refine();
    let chat = &mut state.chat;
    chat.title_from_prompt_if_untitled(&brief);
    chat.focus_input_at_end(now_ms);
    chat.set_input_text(op_editor_core::refine_prompt(family, &brief));
    chat.launch_route = LaunchRoute::Refine;
    Some(brief)
}

/// Record the draft-awaiting-model user + assistant note in chat when no
/// chat agent is configured yet.
pub fn note_draft_awaiting_model(state: &mut EditorState, template_id: &str, brief: &str) {
    let locale = state.editor_ui.locale;
    let name = scene_template_by_id(template_id)
        .map(|template| template.title_for_locale(locale))
        .unwrap_or(template_id);
    let note = op_i18n::translate(locale, "workspace.draft.chatNote").replace("{{name}}", name);
    let chat = &mut state.chat;
    chat.title_from_prompt_if_untitled(brief);
    chat.messages.push(ChatMessage::user(brief));
    chat.messages.push(ChatMessage::assistant(note));
    chat.expand();
}

/// Complete workspace + transcript setup after an imported site document has
/// been swapped into `state`.
pub fn finalize_imported_site_workspace(
    state: &mut EditorState,
    summary: &SiteImportSummary,
    report: QualityReport,
    now_ms: u64,
    use_effective_locale: bool,
) {
    state.editor_ui.home.imported_from =
        op_editor_core::sanitize_import_origin(&summary.source_url);
    let previous_tool = Some(state.tool);
    let options = state.editor_ui.home.draft_for(HomeFamily::Web).clone();
    state.editor_ui.open_workspace_for_generation(
        HomeFamily::Web,
        summary.source_url.clone(),
        options,
        0,
        now_ms,
        previous_tool,
    );
    let workspace = &mut state.editor_ui.workspace;
    workspace.mark_done(0);
    workspace.quality = Some(report);
    state.tool = Tool::Hand;
    state.editor_ui.home.hide();

    let locale = if use_effective_locale {
        state.editor_ui.effective_locale()
    } else {
        state.editor_ui.locale
    };
    let chat = &mut state.chat;
    chat.title_from_prompt_if_untitled(&summary.host);
    chat.messages
        .push(ChatMessage::user(summary.source_url.clone()));
    chat.messages
        .push(ChatMessage::assistant(summary.transcript(locale)));
    chat.expand();
}

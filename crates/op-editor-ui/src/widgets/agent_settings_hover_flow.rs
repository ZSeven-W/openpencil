//! Shared AgentSettingsPanel hover tracking across native and web hosts.
//!
//! Split into a pure [`probe_agent_settings_hover`] phase (while
//! `AgentSettingsPanel<'_>` borrows `EditorState`) and an
//! [`apply_agent_settings_hover`] phase that writes only changed hover slots
//! back into `EditorState`.

use crate::widgets::agent_settings_fonts::FontsHit;
use crate::widgets::agent_settings_panel::{AgentSettingsHit, AgentSettingsPanel};
use crate::{Point2D, Rect};
use op_editor_core::agent_settings::ImageGenProvider;
use op_editor_core::missing_fonts::MissingFontsHover;
use op_editor_core::{AgentSettingsTab, BuiltinAgentPresetKey, EditorState};

/// Snapshot of every hover slot inside `AgentSettingsPanel` at a single pointer position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSettingsHoverSnapshot {
    pub nav: Option<AgentSettingsTab>,
    pub card: usize,
    pub builtin: usize,
    pub acp: usize,
    pub acp_preset: Option<usize>,
    pub preset_hover: Option<BuiltinAgentPresetKey>,
    pub model_hover: Option<usize>,
    pub close_hover: bool,
    pub copy_hover: bool,
    pub server_hover: bool,
    pub add_provider_hover: bool,
    pub add_acp_hover: bool,
    pub image_search_test_hover: bool,
    pub image_search_register_link_hover: bool,
    pub image_add_hover: bool,
    pub image_profile_header_hover: Option<usize>,
    pub image_profile_remove_hover: Option<usize>,
    pub image_profile_provider_hover: Option<usize>,
    pub image_profile_test_hover: Option<usize>,
    pub image_provider_option_hover: Option<(usize, ImageGenProvider)>,
    pub missing_hover: Option<MissingFontsHover>,
    pub font_picker_hover: Option<usize>,
    pub font_import_hover: bool,
}

fn assign_if_changed<T: PartialEq>(slot: &mut T, next: T, changed: &mut bool) {
    if *slot != next {
        *slot = next;
        *changed = true;
    }
}

/// Probe all `AgentSettingsPanel` hover targets at `point`.
///
/// `fonts_panel` lets the web host keep its historical `for_editor` panel for
/// the Fonts tab when the primary `panel` was constructed via `for_web_editor`.
pub fn probe_agent_settings_hover(
    tab: AgentSettingsTab,
    panel: &AgentSettingsPanel<'_>,
    panel_rect: Rect,
    fonts_panel: Option<(&AgentSettingsPanel<'_>, Rect)>,
    point: Point2D,
) -> AgentSettingsHoverSnapshot {
    let is_agents = matches!(tab, AgentSettingsTab::Agents);
    let is_images = matches!(tab, AgentSettingsTab::Images);
    let is_mcp = matches!(tab, AgentSettingsTab::Mcp);

    let nav = panel.nav_at(panel_rect, point);
    let (card, builtin, acp, acp_preset, preset_hover, model_hover) = if is_agents {
        (
            panel.card_at(panel_rect, point).unwrap_or(usize::MAX),
            panel
                .builtin_card_at(panel_rect, point)
                .unwrap_or(usize::MAX),
            panel.acp_card_at(panel_rect, point).unwrap_or(usize::MAX),
            panel.acp_preset_at(panel_rect, point),
            panel.builtin_preset_hover_at(panel_rect, point),
            panel.builtin_model_hover_at(panel_rect, point),
        )
    } else {
        (usize::MAX, usize::MAX, usize::MAX, None, None, None)
    };

    let hit = panel.hit_test(panel_rect, point);
    let close_hover = matches!(hit, AgentSettingsHit::Close);
    let copy_hover = is_mcp && matches!(hit, AgentSettingsHit::CopyMcpClientConfig);
    let server_hover = is_mcp && matches!(hit, AgentSettingsHit::ToggleMcpServer);
    let add_provider_hover = is_agents && matches!(hit, AgentSettingsHit::AddProvider);
    let add_acp_hover = is_agents && matches!(hit, AgentSettingsHit::AddAcpAgent);

    let image_search_test_hover =
        is_images && panel.image_search_test_button_hover_at(panel_rect, point);
    let image_search_register_link_hover =
        is_images && matches!(hit, AgentSettingsHit::OpenImageRegisterLink);
    let image_add_hover = is_images && panel.image_gen_add_button_hover_at(panel_rect, point);
    let image_profile_header_hover = if is_images {
        match hit {
            AgentSettingsHit::ToggleGenConfigEditor(index) => Some(index),
            _ => None,
        }
    } else {
        None
    };
    let image_profile_remove_hover = if is_images {
        match hit {
            AgentSettingsHit::RemoveGenConfig(index) => Some(index),
            _ => None,
        }
    } else {
        None
    };
    let image_profile_provider_hover = if is_images {
        match hit {
            AgentSettingsHit::ToggleGenProviderMenu(index) => Some(index),
            _ => None,
        }
    } else {
        None
    };
    let image_profile_test_hover = if is_images {
        panel.image_gen_profile_test_button_hover_at(panel_rect, point)
    } else {
        None
    };
    let image_provider_option_hover = if is_images {
        match hit {
            AgentSettingsHit::SelectGenProvider { index, provider } => Some((index, provider)),
            _ => None,
        }
    } else {
        None
    };

    let (missing_hover, font_picker_hover, font_import_hover) =
        if matches!(tab, AgentSettingsTab::Fonts) {
            let fonts_hit = match fonts_panel {
                Some((fp, fp_rect)) => fp.hit_test(fp_rect, point),
                None => hit,
            };
            match fonts_hit {
                AgentSettingsHit::Fonts(FontsHit::ChooseFont(row)) => {
                    (Some(MissingFontsHover::ChooseFile(row)), None, false)
                }
                AgentSettingsHit::Fonts(FontsHit::RemoveImportedFont(row)) => {
                    (Some(MissingFontsHover::RemoveImported(row)), None, false)
                }
                AgentSettingsHit::Fonts(FontsHit::SelectFont(index)) => (None, Some(index), false),
                AgentSettingsHit::Fonts(FontsHit::ImportFont(_)) => (None, None, true),
                _ => (None, None, false),
            }
        } else {
            (None, None, false)
        };

    AgentSettingsHoverSnapshot {
        nav,
        card,
        builtin,
        acp,
        acp_preset,
        preset_hover,
        model_hover,
        close_hover,
        copy_hover,
        server_hover,
        add_provider_hover,
        add_acp_hover,
        image_search_test_hover,
        image_search_register_link_hover,
        image_add_hover,
        image_profile_header_hover,
        image_profile_remove_hover,
        image_profile_provider_hover,
        image_profile_test_hover,
        image_provider_option_hover,
        missing_hover,
        font_picker_hover,
        font_import_hover,
    }
}

/// Apply a probed [`AgentSettingsHoverSnapshot`] to `state`, returning `true`
/// if any hover field changed.
pub fn apply_agent_settings_hover(
    state: &mut EditorState,
    snap: AgentSettingsHoverSnapshot,
) -> bool {
    let mut changed = false;
    let s = &mut state.editor_ui.agent_settings;
    assign_if_changed(&mut s.hover_nav, snap.nav, &mut changed);
    assign_if_changed(&mut s.hover_provider, snap.card, &mut changed);
    assign_if_changed(&mut s.hover_builtin_agent, snap.builtin, &mut changed);
    assign_if_changed(&mut s.hover_acp_agent, snap.acp, &mut changed);
    assign_if_changed(&mut s.hover_acp_preset, snap.acp_preset, &mut changed);
    assign_if_changed(
        &mut s.builtin_preset_menu_hover,
        snap.preset_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.builtin_model_menu_hover,
        snap.model_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_agent_settings_close,
        snap.close_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_mcp_client_config_copy,
        snap.copy_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_mcp_server_button,
        snap.server_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_add_provider,
        snap.add_provider_hover,
        &mut changed,
    );
    assign_if_changed(&mut s.hover_add_acp_agent, snap.add_acp_hover, &mut changed);
    assign_if_changed(
        &mut s.hover_image_search_test_button,
        snap.image_search_test_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_image_search_register_link,
        snap.image_search_register_link_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_image_gen_add_button,
        snap.image_add_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_image_gen_profile_header,
        snap.image_profile_header_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_image_gen_profile_remove,
        snap.image_profile_remove_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_image_gen_profile_provider,
        snap.image_profile_provider_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_image_gen_profile_test,
        snap.image_profile_test_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut s.hover_image_gen_provider_option,
        snap.image_provider_option_hover,
        &mut changed,
    );

    let ui = &mut state.editor_ui;
    assign_if_changed(
        &mut ui.missing_fonts_hover,
        snap.missing_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut ui.font_picker.hover,
        snap.font_picker_hover,
        &mut changed,
    );
    assign_if_changed(
        &mut ui.font_picker_import_hover,
        snap.font_import_hover,
        &mut changed,
    );

    changed
}

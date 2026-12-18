use super::editor_state_ext::{theme_for, toolbar_hover, translate};
use super::host_canvas_geometry as geometry;
use super::tooltip::{
    self, TooltipPlacement, TOOLTIP_ANCHOR_GAP, TOOLTIP_HEIGHT, TOOLTIP_VIEWPORT_INSET,
};
use super::top_bar_tooltip::TOOLTIP_DWELL_MS;
use super::{AlignToolbar, AlignToolbarHit, GitPanel, PaintCx, Toolbar};
use crate::{Point2D, Rect};
use op_editor_core::editor_ui_state::EditorUiState;
use op_editor_core::toolbar_state::{ControlHint, HintGroup};
use op_editor_core::{
    AlignAction, BooleanOp, ChatFooterButton, ChatHeaderButton, DesignMdButton, EditorState,
    StatusBarButton, Tool, ToolbarAction, ToolbarHover, VariablesPanelButton,
};

fn desktop(mac: &'static str, other: &'static str) -> Option<&'static str> {
    if cfg!(target_arch = "wasm32") {
        None
    } else if cfg!(target_os = "macos") {
        Some(mac)
    } else {
        Some(other)
    }
}

fn hint(
    group: HintGroup,
    rect: Rect,
    key: &'static str,
    shortcut: Option<&'static str>,
) -> ControlHint {
    ControlHint {
        group,
        key,
        shortcut,
        anchor: [rect.origin.x, rect.origin.y, rect.size.x, rect.size.y],
        since_ms: 0,
    }
}

fn tool_hint(button: ToolbarHover, rect: Rect) -> Option<ControlHint> {
    use ToolbarAction::*;
    let (key, shortcut) = match button {
        ToolbarHover::Tool(Tool::Select) => ("toolbar.select", Some("V")),
        ToolbarHover::Tool(Tool::Text) => ("toolbar.text", Some("T")),
        ToolbarHover::Tool(Tool::Hand) => ("toolbar.hand", Some("H")),
        ToolbarHover::Tool(Tool::Frame) => ("toolbar.frame", Some("F")),
        ToolbarHover::Tool(_) => return None,
        ToolbarHover::ShapeSlot => ("shapes.shapeTools", None),
        ToolbarHover::Action(Undo) => ("toolbar.undo", desktop("⌘Z", "Ctrl+Z")),
        ToolbarHover::Action(Redo) => ("toolbar.redo", desktop("⇧⌘Z", "Ctrl+Shift+Z")),
        ToolbarHover::Action(ToggleVariablesPanel) => {
            ("toolbar.variables", desktop("⇧⌘V", "Ctrl+Shift+V"))
        }
        ToolbarHover::Action(ToggleDesignPanel) => {
            ("toolbar.designSystem", desktop("⇧⌘D", "Ctrl+Shift+D"))
        }
        ToolbarHover::Action(ToggleComments) => ("comments.title", Some("C")),
    };
    Some(hint(HintGroup::Tools, rect, key, shortcut))
}

fn selection_hint(hit: AlignToolbarHit, rect: Rect) -> ControlHint {
    use AlignToolbarHit::{Align, Boolean};
    let (key, shortcut) = match hit {
        Align(AlignAction::Left) => ("text.alignLeft", None),
        Align(AlignAction::CenterH) => ("tooltip.align.centerH", None),
        Align(AlignAction::Right) => ("text.alignRight", None),
        Align(AlignAction::Top) => ("tooltip.align.top", None),
        Align(AlignAction::CenterV) => ("tooltip.align.centerV", None),
        Align(AlignAction::Bottom) => ("tooltip.align.bottom", None),
        Align(AlignAction::DistributeH) => ("tooltip.align.distributeH", None),
        Align(AlignAction::DistributeV) => ("tooltip.align.distributeV", None),
        Boolean(BooleanOp::Union) => ("layerMenu.booleanUnion", desktop("⌥⌘U", "Ctrl+Alt+U")),
        Boolean(BooleanOp::Subtract) => ("layerMenu.booleanSubtract", desktop("⌥⌘S", "Ctrl+Alt+S")),
        Boolean(BooleanOp::Intersect) => {
            ("layerMenu.booleanIntersect", desktop("⌥⌘I", "Ctrl+Alt+I"))
        }
        Boolean(BooleanOp::Exclude) => ("layerMenu.booleanExclude", desktop("⌥⌘X", "Ctrl+Alt+X")),
    };
    hint(HintGroup::Selection, rect, key, shortcut)
}

fn blocked(ui: &EditorUiState) -> bool {
    ui.touch_chrome()
        || ui.hint_pointer_down
        || ui.pressed_button.is_some()
        || ui.preview.mode
        || ui.home.visible
        || ui.workspace.visible
        || ui.topbar_button_hover.is_some()
        || ui.shape_picker.open
        || ui.locale_picker.open
        || ui.file_menu_open
        || ui.import_menu_open
        || ui.account_menu_open
        || ui.export_quick_menu_open
        || ui.agent_settings_open
        || ui.login_modal_open
        || ui.export_dialog_open
        || ui.figma_import_open
        || ui.icon_picker.open
        || ui.chat_model_picker.open
        || ui.layer_context_menu.is_some()
        || ui.missing_fonts_modal_open
        || ui.component_browser_open
        || ui.collab.panel.open
}

pub(super) fn property_label(action: super::PropertyPanelAction) -> Option<&'static str> {
    use super::property_panel::TextGrowthValue;
    use super::PropertyPanelAction::*;
    use op_editor_core::FlexLayout;
    Some(match action {
        SetFlexLayout(FlexLayout::Free) => "layout.freedom",
        SetFlexLayout(FlexLayout::Horizontal) => "layout.horizontal",
        SetFlexLayout(FlexLayout::Vertical) => "layout.vertical",
        SetTextGrowth(TextGrowthValue::Auto) => "textLayout.autoWidthDesc",
        SetTextGrowth(TextGrowthValue::FixedWidth) => "textLayout.autoHeightDesc",
        SetTextGrowth(TextGrowthValue::FixedWidthHeight) => "textLayout.fixedDesc",
        TogglePaddingModePopover => "padding.paddingMode",
        CreateComponent => "property.createComponent",
        GoToComponent => "property.goToComponent",
        DetachInstance => "property.detachInstance",
        _ => return None,
    })
}

fn target(
    state: &EditorState,
    point: Point2D,
    viewport: Point2D,
    git: Option<Rect>,
    layer_owner: u64,
) -> Option<ControlHint> {
    let ui = &state.editor_ui;
    if blocked(ui) {
        return None;
    }
    let anchor = Rect::xywh(point.x - 8.0, point.y - 12.0, 16.0, 24.0);
    if ui.variables_panel_open {
        let key = match ui.variables_panel_hover? {
            VariablesPanelButton::AddTheme => "variables.addTheme",
            VariablesPanelButton::AddVariant => "variables.addVariant",
            VariablesPanelButton::Close => "common.close",
            _ => return None,
        };
        return Some(hint(HintGroup::Variables, anchor, key, None));
    }
    if ui.design_md_panel.open {
        let key = match ui.design_md_panel.hover? {
            DesignMdButton::Import => "designMd.import",
            DesignMdButton::Export => "designMd.export",
            DesignMdButton::AutoGenerate => "designMd.autoGenerate",
            DesignMdButton::Close => "common.close",
            _ => return None,
        };
        return Some(hint(HintGroup::Design, anchor, key, None));
    }
    if ui.git_panel.open {
        let panel = GitPanel::for_editor(state)?;
        if !panel.is_ready_state() {
            return None;
        }
        let (pull, push, more) = panel.ready_header_buttons(git?);
        let remote = &ui.git_panel;
        let (rect, key) = if pull.contains(point) {
            (
                pull,
                if remote.remotes.is_empty() {
                    "git.pull.noRemote"
                } else {
                    "git.pull.tooltip"
                },
            )
        } else if push.contains(point) {
            (
                push,
                if remote.remotes.is_empty() {
                    "git.push.noRemote"
                } else if remote.ahead == 0 {
                    "git.push.upToDate"
                } else {
                    "git.push.tooltip_other"
                },
            )
        } else if more.contains(point) {
            (more, "git.header.overflowMoreActions")
        } else {
            return None;
        };
        return Some(hint(HintGroup::Git, rect, key, None));
    }
    if let Some(button) = ui.chat_header_hover {
        let key = match button {
            ChatHeaderButton::ToggleCollapse
                if ui.chat_composer_only() && ui.composer_collapsed =>
            {
                "ai.restore"
            }
            ChatHeaderButton::ToggleCollapse => "ai.collapse",
            ChatHeaderButton::ToggleMaximize if ui.chat_composer_only() => "leftPanel.tab.chat",
            ChatHeaderButton::ToggleMaximize if state.chat.maximized => "ai.restore",
            ChatHeaderButton::ToggleMaximize => "ai.maximize",
            ChatHeaderButton::NewChat => return None,
        };
        return Some(hint(HintGroup::Chat, anchor, key, None));
    }
    if let Some(button) = ui.chat_footer_hover {
        let key = match button {
            ChatFooterButton::AddAttachment => "ai.attachImage",
            ChatFooterButton::Send => "ai.sendMessage",
            ChatFooterButton::Stop => "ai.stopGenerating",
            _ => return None,
        };
        return Some(hint(HintGroup::Chat, anchor, key, None));
    }
    if let Some(button) = ui.statusbar_hover {
        let rect = geometry::status_bar_rect(state, viewport.x, viewport.y)?;
        if rect.contains(point) {
            let (key, shortcut) = match button {
                StatusBarButton::Search => ("statusbar.focusContent", None),
                StatusBarButton::ZoomIn => ("statusbar.zoomIn", None),
                StatusBarButton::ZoomOut => ("statusbar.zoomOut", None),
                StatusBarButton::Timeline => ("motion.timeline.toggle", desktop("M", "M")),
                StatusBarButton::Connections
                | StatusBarButton::ConnectionMenu
                | StatusBarButton::ShowJumps
                | StatusBarButton::ShowNotes
                | StatusBarButton::ScaleFlowLabels
                | StatusBarButton::ShowAll
                | StatusBarButton::HideAll => return None,
            };
            return Some(hint(HintGroup::Status, anchor, key, shortcut));
        }
    }
    let rail = geometry::layer_panel_rect(state, viewport.y);
    if ui.sidebar_open
        && rail.contains(point)
        && !super::slides_panel_flow::slides_tab_active(state)
        && !super::slides_panel_flow::chat_tab_active(state)
    {
        use super::LayerPanelHit;
        let rect = super::slides_panel_flow::layers_content_rect(state, rail);
        if !rect.contains(point) || point.x < rect.origin.x + rect.size.x - 72.0 {
            return None;
        }
        let panel = super::LayerPanel::from_editor_owned(state, layer_owner);
        let key = match panel.hit_test(rect, point)? {
            LayerPanelHit::AddPage => "pages.addPage",
            LayerPanelHit::DeletePage(_) => "common.delete",
            LayerPanelHit::ToggleLocked(_) => "layerMenu.toggleLock",
            LayerPanelHit::ToggleHidden(_) => "layerMenu.toggleVisibility",
            _ => return None,
        };
        return Some(hint(HintGroup::Layers, anchor, key, None));
    }
    if ui.property_action_hover.is_some()
        && geometry::property_panel_rect(state, viewport.x, viewport.y).contains(point)
        && !super::host_input_flow::any_property_popover_open(state)
    {
        return Some(hint(
            HintGroup::Properties,
            anchor,
            ui.property_hint_key?,
            None,
        ));
    }
    let canvas = geometry::canvas_rect(state, viewport.x, viewport.y);
    if !canvas.contains(point) {
        return None;
    }
    if let Some((hit, rect)) = (point.y <= canvas.origin.y + 16.0 + super::ALIGN_TOOLBAR_HEIGHT)
        .then(|| AlignToolbar::for_canvas_region(canvas, state))
        .flatten()
        .and_then(|bar| bar.button_at(point))
    {
        return Some(selection_hint(hit, rect));
    }
    if let Some(button) = ui
        .toolbar_hover
        .filter(|_| geometry::toolbar_fits(canvas.size.x))
    {
        let (hit, rect) =
            Toolbar::for_editor(state).button_at(geometry::toolbar_rect_for(state), point)?;
        if toolbar_hover(hit) == button {
            return tool_hint(button, rect);
        }
    }
    None
}

pub fn update(
    state: &mut EditorState,
    point: Point2D,
    viewport: Point2D,
    git: Option<Rect>,
    layer_owner: u64,
    now_ms: u64,
) -> bool {
    let mut next = target(state, point, viewport, git, layer_owner);
    let current = &mut state.editor_ui.control_hint;
    if let Some(new) = &mut next {
        new.since_ms = current
            .filter(|old| old.group == new.group)
            .map_or(now_ms, |old| old.since_ms);
        if let Some(old) = current.filter(|old| {
            old.group == new.group
                && old.key == new.key
                && !matches!(
                    new.group,
                    HintGroup::Tools | HintGroup::Selection | HintGroup::Git
                )
        }) {
            if (old.anchor[0] - new.anchor[0]).abs() < 12.0
                && (old.anchor[1] - new.anchor[1]).abs() < 12.0
            {
                new.anchor = old.anchor;
            }
        }
    }
    let changed = *current != next;
    *current = next;
    changed
}

fn due(ui: &EditorUiState) -> Option<u64> {
    let hint = ui.control_hint?;
    if blocked(ui) {
        return None;
    }
    Some(hint.since_ms.saturating_add(TOOLTIP_DWELL_MS))
}

pub fn next_deadline_ms(ui: &EditorUiState, now_ms: u64) -> Option<u64> {
    due(ui).filter(|deadline| *deadline > now_ms)
}

pub fn visible(ui: &EditorUiState, now_ms: u64) -> bool {
    due(ui).is_some_and(|deadline| deadline <= now_ms)
}

pub fn paint(
    cx: &mut PaintCx<'_>,
    ui: &EditorUiState,
    viewport: Point2D,
    now_ms: u64,
) -> Option<Rect> {
    let hint = ui.control_hint?;
    if !visible(ui, now_ms) {
        return None;
    }
    let count_label;
    let label = if hint.key == "git.push.tooltip_other" {
        count_label = op_i18n::translate_with(
            ui.effective_locale(),
            if ui.git_panel.ahead == 1 {
                "git.push.tooltip_one"
            } else {
                hint.key
            },
            &[("count", &ui.git_panel.ahead.to_string())],
        );
        count_label.as_str()
    } else {
        translate(ui, hint.key)
    };
    let width = tooltip::tooltip_width(cx, label, hint.shortcut);
    let [left, top, wide, high] = hint.anchor;
    let anchor = Rect::xywh(left, top, wide, high);
    let inset = TOOLTIP_VIEWPORT_INSET;
    let gap = TOOLTIP_ANCHOR_GAP;
    let mut rect =
        if hint.group == HintGroup::Tools && left + wide + gap + width <= viewport.x - inset {
            Rect::xywh(
                left + wide + gap,
                top + (high - TOOLTIP_HEIGHT) * 0.5,
                width,
                TOOLTIP_HEIGHT,
            )
        } else {
            let side = if top + high + gap + TOOLTIP_HEIGHT > viewport.y - inset
                || matches!(hint.group, HintGroup::Status | HintGroup::Chat)
                    && top > TOOLTIP_HEIGHT + gap + inset
            {
                TooltipPlacement::Above
            } else {
                TooltipPlacement::Below
            };
            tooltip::tooltip_rect(
                width,
                anchor,
                side,
                Some(tooltip::viewport_clamp(viewport.x)),
            )
        };
    rect.origin.y = rect
        .origin
        .y
        .clamp(inset, (viewport.y - inset - TOOLTIP_HEIGHT).max(inset));
    tooltip::paint_tooltip_frame(
        cx,
        &theme_for(ui),
        rect,
        label,
        hint.shortcut,
        jian_widgets::centered_text_baseline_y(rect, tooltip::TOOLTIP_FONT_SIZE),
    );
    Some(rect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_capture_backend::CaptureBackend;

    #[test]
    fn control_tooltip_dwell_stays_with_column_and_paints_to_its_right() {
        let mut state = EditorState::new();
        let viewport = Point2D::new(1400., 900.);
        let bar = geometry::toolbar_rect_for(&state);
        let mut backend = CaptureBackend::default();
        let mut cx = PaintCx {
            backend: &mut backend,
        };
        let mut keys = Vec::new();
        let toolbar = Toolbar::for_editor(&state);
        for offset in 0..bar.size.y as i32 {
            let point = Point2D::new(bar.origin.x + bar.size.x / 2., bar.origin.y + offset as f32);
            let Some(hit) = toolbar.hit_test(bar, point) else {
                continue;
            };
            state.editor_ui.toolbar_hover = Some(toolbar_hover(hit));
            update(&mut state, point, viewport, None, 0, 1000 + offset as u64);
            let ui = &state.editor_ui;
            let control = ui.control_hint.unwrap();
            if keys.last() == Some(&control.key) {
                continue;
            }
            keys.push(control.key);
            assert_ne!(translate(ui, control.key), control.key);
            assert!(paint(&mut cx, ui, viewport, 1000).is_none());
            let rect = paint(&mut cx, ui, viewport, 1000 + TOOLTIP_DWELL_MS + 10).unwrap();
            assert!(rect.origin.x > point.x);
            assert!(rect.origin.x + rect.size.x <= viewport.x);
        }
        assert_eq!(keys.len(), 10);
        state.editor_ui.touch = true;
        assert!(!visible(&state.editor_ui, 2000));
        state.editor_ui.touch = false;
        state.editor_ui.shape_picker.open = true;
        assert_eq!(next_deadline_ms(&state.editor_ui, 1000), None);
        assert!(!visible(&state.editor_ui, 2000));
    }

    #[test]
    fn control_tooltip_hides_during_press_and_restarts_between_groups() {
        let mut state = EditorState::new();
        let viewport = Point2D::new(1400., 900.);
        let point = Point2D::new(300., 150.);
        state.editor_ui.chat_footer_hover = Some(ChatFooterButton::AddAttachment);
        update(&mut state, point, viewport, None, 0, 100);
        assert!(visible(&state.editor_ui, 600));
        state.editor_ui.variables_panel_open = true;
        state.editor_ui.variables_panel_hover = Some(VariablesPanelButton::AddVariant);
        update(&mut state, point, viewport, None, 0, 600);
        assert_eq!(
            next_deadline_ms(&state.editor_ui, 600),
            Some(600 + TOOLTIP_DWELL_MS)
        );
        assert_eq!(
            state.editor_ui.control_hint.unwrap().key,
            "variables.addVariant"
        );
        state.editor_ui.hint_pointer_down = true;
        update(&mut state, point, viewport, None, 0, 700);
        assert!(state.editor_ui.control_hint.is_none());
    }
}

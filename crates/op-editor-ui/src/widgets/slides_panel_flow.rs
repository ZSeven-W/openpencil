//! Shared tab / press / hover / release flow for the left rail's slides
//! tab.
//!
//! Both hosts hit-test the same rects and run the same state machine, so
//! all of it lives here and each host keeps only its platform tail (frame
//! the board, apply the reorder, start the presentation, repaint). The
//! native↔web `widget_host` pair has drifted apart every time a flow was
//! written twice; this one is written once.
//!
//! The gesture: press marks a row pressed, movement past the drag
//! threshold turns the press into a reorder, release either frames the
//! row's board (a click) or moves the board in the child order (a
//! drag). Deciding on release is what lets a click with a shaky hand
//! still navigate.

use op_editor_core::scene_template_catalog::TemplateScene;
use op_editor_core::{EditorState, LeftPanelTab, NodeId, SlidesDrag, SlidesPanelTarget};

use crate::layout_scene::LayoutScene;
use crate::widgets::deck_boards::{board_chips, reorder_target_index, BoardChip};
use crate::widgets::slides_panel::{
    drag_is_live, SlidesPanel, SlidesPanelLayout, SlidesPanelTabs, SlidesTabRow,
    DEFAULT_BOARD_ASPECT,
};
use crate::widgets::slides_panel_actions::{
    selected_slides_export_supported, SlidesActionLabels, SlidesActionState,
};
use crate::{Point2D, Rect};

/// What a press on the panel amounted to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlidesPress {
    /// The point is not on the panel — the host falls through to the
    /// tiers below.
    Missed,
    /// The panel owns the press. It landed on something when `Some`,
    /// and on bare panel chrome when `None`; either way nothing below
    /// may see it.
    Claimed(Option<SlidesPanelTarget>),
}

/// What a release on the panel amounted to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlidesRelease {
    /// No press was in flight.
    Idle,
    /// A press was in flight but activated nothing (released off the
    /// target, or dropped where it started).
    Cancelled,
    /// Show this tab.
    SelectTab(LeftPanelTab),
    /// Frame this slide's board.
    Activate(usize),
    /// Move the board at `from` to child index `to`.
    Reorder {
        from: usize,
        to: usize,
    },
    /// Start presenting.
    Present,
    PresentFromStart,
    /// Show or hide the export dropdown. The flow has already written
    /// the new state; the host only has to repaint.
    ToggleExportMenu,
    /// Export every slide on the page as a slide-per-page PDF. The flow
    /// has already queued the file action.
    ExportAllSlides,
    /// Export only the selected slides. **Reachable only when
    /// [`selected_slides_export_supported`] is true**, which no host
    /// enables today — see that function for what has to land first.
    ExportSelectedSlides,
}

/// What the navigator tab is called for this document.
///
/// The scenario picks the WORD — a deck lists slides, a card set lists
/// cards — but never whether the tab exists; see
/// [`slides_tab_available`]. A document with no scenario recorded gets
/// the neutral "Slides", which is what the boards of an ordinary design
/// page are to a navigator.
pub fn slides_tab_label_key(state: &EditorState) -> &'static str {
    match state.editor_ui.scenario {
        Some(TemplateScene::Card) => "slidesPanel.tabCards",
        _ => "slidesPanel.tabSlides",
    }
}

/// Whether the left rail shows its tab row for this document.
///
/// The desktop row is ALWAYS there: 对话 and 图层 exist for every
/// document, so the rail is a three-tab (or, without boards, two-tab)
/// surface even on a pristine starter file. Only the 幻灯片 TAB is
/// board-gated — see [`slides_tab_available`]. Touch keeps the older
/// rule (row only when there are boards): its rail is a Layers sheet
/// and its chat is a bottom sheet, so a boardless touch document would
/// get a row with nothing to switch to.
///
/// Presenting hides it along with the whole rail, so this answers
/// `false` there too and no host can paint tabs over a presentation.
pub fn tab_row_visible(state: &EditorState) -> bool {
    !state.editor_ui.preview.mode
        && (!state.editor_ui.touch_chrome() || slides_tab_available(state))
}

/// Whether this document has a slides tab to offer — the old meaning
/// of `tab_row_visible`, kept whole: having boards is the whole test.
///
/// A page with frames on it has an order, so it gets the navigator;
/// a page with none has nothing to list, so the rail keeps its other
/// tabs only. A stale `Slides` selection on a document that lost its
/// boards falls back through this gate (see [`slides_tab_active`]).
pub fn slides_tab_available(state: &EditorState) -> bool {
    !state.editor_ui.preview.mode && !board_chips(state).is_empty()
}

/// Whether the Chat tab owns the rail's BODY — the pinned chat panel
/// paints there instead of the layer tree (see
/// `host_canvas_geometry::pinned_chat`). Never on touch chrome: touch
/// never offers the tab, and `enter_chat_tab` refuses to select it.
pub fn chat_tab_active(state: &EditorState) -> bool {
    state.editor_ui.chat_tab_available() && state.editor_ui.slides_panel.tab == LeftPanelTab::Chat
}

/// The row's three labels plus which optional tabs exist — the ONE
/// description both the rects and the paint read, so the pill that is
/// laid out is the pill that is drawn.
pub fn tab_row_desc(state: &EditorState) -> SlidesTabRow<'static> {
    let ui = &state.editor_ui;
    let translate = crate::widgets::editor_state_ext::translate;
    SlidesTabRow {
        chat_label: translate(ui, "leftPanel.tab.chat"),
        layers_label: translate(ui, "layers.title"),
        slides_label: translate(ui, slides_tab_label_key(state)),
        chat_available: ui.chat_tab_available(),
        slides_available: slides_tab_available(state),
    }
}

/// The three tab labels for this document, already translated:
/// `(chat, layers, slides)`.
///
/// The single place either host or the layout reads them from: the tab
/// row's rects are sized from the labels, so a caller resolving its own
/// copy could paint a pill that does not match the one it hit-tests.
pub fn tab_labels(state: &EditorState) -> (&'static str, &'static str, &'static str) {
    let desc = tab_row_desc(state);
    (desc.chat_label, desc.layers_label, desc.slides_label)
}

/// The tab row's rects for a rail occupying `panel`, or `None` when
/// this document shows no tab row.
pub fn tab_row(state: &EditorState, panel: Rect) -> Option<SlidesPanelTabs> {
    tab_row_visible(state).then(|| tabs_for_state(state, panel))
}

fn tabs_for_state(state: &EditorState, panel: Rect) -> SlidesPanelTabs {
    let desc = tab_row_desc(state);
    let active = match state.editor_ui.slides_panel.tab {
        LeftPanelTab::Chat if !desc.chat_available => LeftPanelTab::Layers,
        tab => tab,
    };
    if state.editor_ui.touch_chrome() {
        SlidesPanelTabs::new_touch(panel, active, &desc)
    } else {
        SlidesPanelTabs::new(panel, active, &desc)
    }
}

/// The rail rect the Layers tree gets: the whole panel, less the tab
/// row when one is shown.
///
/// The single source for "where do the layer rows start" — paint,
/// hit-test, drag and scroll all derive from it, so a tab row can never
/// shift the painted rows out from under their own click targets.
pub fn layers_content_rect(state: &EditorState, panel: Rect) -> Rect {
    match tab_row(state, panel) {
        Some(tabs) => tabs.content_rect(panel),
        None => panel,
    }
}

/// Whether the slides tab is the one on show. False whenever the
/// document has no slides tab to offer, so a stale tab selection cannot
/// strand a document that stopped being a deck on a navigator it no
/// longer has. (A stale CHAT selection can never strand: the tab is
/// always available on the chrome that can select it.)
pub fn slides_tab_active(state: &EditorState) -> bool {
    slides_tab_available(state) && state.editor_ui.slides_panel.tab == LeftPanelTab::Slides
}

/// The slides listed in the panel, in page order.
pub fn slides(state: &EditorState) -> Vec<BoardChip> {
    board_chips(state)
}

/// Each board's width / height, in page order — one per chip, because
/// a page may hold a phone screen next to a dashboard and each is fitted
/// into the row box on its own terms.
///
/// Falls back to 16:9 for any board the scene has not resolved yet,
/// which happens on the first frame after a document opens.
pub fn board_aspects(chips: &[BoardChip], scene: &LayoutScene) -> Vec<f32> {
    chips
        .iter()
        .map(|chip| {
            let bounds = scene
                .active_page()
                .and_then(|page| page.find(&chip.id))
                .map(|node| node.aggregate_bounds());
            match bounds {
                Some(rect) if rect.size.x > 0.0 && rect.size.y > 0.0 => rect.size.x / rect.size.y,
                _ => DEFAULT_BOARD_ASPECT,
            }
        })
        .collect()
}

/// How many of the LISTED slides the current selection covers.
///
/// Counted over `chips` — the very boards the rows are painted from —
/// rather than over `export_batch::selected_frame_count`, which answers
/// a related but different question (top-level *frames*, for the File
/// menu's batch export). Deriving it from the list is what makes the
/// `(N)` on the menu row incapable of disagreeing with the rows the user
/// can see selected.
pub fn selected_slide_count(state: &EditorState, chips: &[BoardChip]) -> usize {
    chips
        .iter()
        .filter(|chip| state.selection.contains(&NodeId::new(chip.id.clone())))
        .count()
}

/// Everything the action bar needs that is not geometry.
pub fn action_state(state: &EditorState, chips: &[BoardChip]) -> SlidesActionState {
    SlidesActionState {
        export_menu_open: state.editor_ui.slides_panel.export_menu_open,
        selected_slides: selected_slide_count(state, chips),
        selected_export_supported: selected_slides_export_supported(),
    }
}

/// Resolved slides-panel snapshot shared by native and web widget hosts.
pub struct SlidesFrame {
    pub chips: Vec<BoardChip>,
    pub active: Option<usize>,
    pub layout: SlidesPanelLayout,
}

/// Build a [`SlidesFrame`] when the slides tab is active for `panel_rect`.
pub fn resolve_frame(
    state: &EditorState,
    scene: &LayoutScene,
    panel_rect: Rect,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<SlidesFrame> {
    let chips = slides(state);
    let layout = layout(state, &chips, scene, panel_rect)?;
    let canvas = crate::widgets::host_canvas_geometry::canvas_rect(state, viewport_w, viewport_h);
    let active = crate::widgets::deck_boards::active_chip_index(&chips, scene, state, canvas);
    Some(SlidesFrame {
        chips,
        active,
        layout,
    })
}

/// Paint just the rail tab row when another tab owns the rail body.
pub fn paint_tab_row(
    backend: &mut dyn crate::RenderBackend,
    state: &EditorState,
    theme: &crate::Theme,
    tabs: &SlidesPanelTabs,
) {
    let desc = tab_row_desc(state);
    let mut cx = crate::widgets::PaintCx { backend };
    tabs.paint(&mut cx, theme, state.editor_ui.slides_panel.hover, &desc);
}

/// Route a press against the slides panel if active, else against the tab row.
pub fn press_panel_or_tabs(
    state: &mut EditorState,
    slides_frame: Option<&SlidesFrame>,
    tabs: Option<&SlidesPanelTabs>,
    point: Point2D,
) -> bool {
    if let Some(slides) = slides_frame {
        return !matches!(press(state, &slides.layout, point), SlidesPress::Missed);
    }
    let Some(tabs) = tabs else {
        return false;
    };
    let Some(target) = tabs.hit(point) else {
        return false;
    };
    state.editor_ui.slides_panel.pressed = Some(target);
    state.editor_ui.slides_panel.hover = Some(target);
    true
}

/// Route a cursor move against the slides panel if active, else the tab row.
/// Returns `(owns_point, changed)`.
pub fn hover_panel_or_tabs(
    state: &mut EditorState,
    slides_frame: Option<&SlidesFrame>,
    tabs: Option<&SlidesPanelTabs>,
    point: Point2D,
) -> (bool, bool) {
    if let Some(slides) = slides_frame {
        let changed = cursor_move(state, &slides.layout, point);
        let owns =
            slides.layout.contains_point(point) || state.editor_ui.slides_panel.drag.is_some();
        return (owns, changed);
    }
    let Some(tabs) = tabs else {
        let changed = state.editor_ui.slides_panel.clear_pointer();
        return (false, changed);
    };
    let changed = tab_cursor_move(state, tabs, point);
    (tabs.hit(point).is_some(), changed)
}

/// Build the panel's layout for the current document, or `None` when
/// the slides tab is not showing. The single entry point both hosts'
/// paint and hit-test go through, so neither can lay the rows out its
/// own way.
pub fn layout(
    state: &EditorState,
    chips: &[BoardChip],
    scene: &LayoutScene,
    panel: Rect,
) -> Option<SlidesPanelLayout> {
    if !slides_tab_active(state) {
        return None;
    }
    SlidesPanelLayout::new(
        panel,
        tabs_for_state(state, panel),
        &board_aspects(chips, scene),
        state.editor_ui.slides_panel.scroll.offset,
        action_state(state, chips),
    )
}

/// The action bar's four labels, owned.
///
/// Owned rather than `&'static str` because one of them carries a count
/// and has to be formatted. Resolved here so both hosts get the same
/// four strings from one place — the labels decide nothing about
/// geometry (the bar splits its width evenly and the menu takes the
/// rail's), so this is presentation only.
pub struct SlidesActionText {
    pub present: &'static str,
    pub from_start: &'static str,
    pub export: &'static str,
    pub export_all: &'static str,
    pub export_selected: String,
}

impl SlidesActionText {
    /// Borrow the four labels in the shape the widget paints from.
    pub fn labels(&self) -> SlidesActionLabels<'_> {
        SlidesActionLabels {
            present: self.present,
            from_start: self.from_start,
            export: self.export,
            export_all: self.export_all,
            export_selected: &self.export_selected,
        }
    }
}

/// Resolve the action bar's labels for this document. `selected` is the
/// count [`selected_slide_count`] returned, substituted into the second
/// menu row so the row always states what it would act on — including
/// `(0)`, where it also paints disabled.
pub fn action_labels(state: &EditorState, selected: usize) -> SlidesActionText {
    let ui = &state.editor_ui;
    let translate = crate::widgets::editor_state_ext::translate;
    SlidesActionText {
        present: translate(ui, "slidesPanel.present"),
        from_start: translate(ui, "slidesPanel.presentFromStart"),
        export: translate(ui, "slidesPanel.exportPdf"),
        export_all: translate(ui, "slidesPanel.exportAllSlides"),
        export_selected: translate(ui, "slidesPanel.exportSelectedSlides")
            .replace("{{count}}", &selected.to_string()),
    }
}

/// The widget for the current state, ready to paint.
pub fn widget<'a>(
    active: Option<usize>,
    state: &EditorState,
    tabs: &'a SlidesTabRow<'a>,
    actions: SlidesActionLabels<'a>,
) -> SlidesPanel<'a> {
    let panel = state.editor_ui.slides_panel;
    let dragging = panel.drag.is_some_and(|drag| drag_is_live(&drag));
    SlidesPanel {
        active,
        // A hover wash under the drop bar reads as a second answer to
        // "where does this land", so the carried row owns the list
        // alone. Hover is still TRACKED during the drag — the release
        // checks it to tell a drop from a click.
        hover: panel.hover.filter(|_| !dragging),
        drag: panel.drag,
        thumbnails_supported: state.editor_ui.slide_thumbnails_supported,
        tabs,
        actions,
    }
}

/// Route a press at `point`. Records what was pressed and arms the
/// drag; nothing moves until the release.
///
/// **An open export dropdown is answered first, before the panel's own
/// bounds are even consulted.** It is the topmost surface in the rail
/// and it dismisses like every other dropdown in the app: a press that
/// is neither on one of its rows nor on its chrome closes it and is
/// swallowed, so the click that dismisses a menu never also does
/// something underneath it. That is the same contract
/// `press_flow::press_export_quick_menu` gives the TopBar's dropdown.
pub fn press(state: &mut EditorState, layout: &SlidesPanelLayout, point: Point2D) -> SlidesPress {
    if state.editor_ui.slides_panel.export_menu_open
        && !layout.actions.over_menu(point)
        && layout.actions.button_at(point) != Some(SlidesPanelTarget::ExportMenu)
    {
        // A dismiss: neither a row, nor the menu's own chrome, nor the
        // button the menu hangs off — that one is excluded because its
        // release TOGGLES, and closing here as well would reopen the
        // menu on the very click meant to shut it.
        state.editor_ui.slides_panel.close_export_menu();
        let panel = &mut state.editor_ui.slides_panel;
        panel.pressed = None;
        panel.hover = None;
        panel.drag = None;
        return SlidesPress::Claimed(None);
    }
    if !layout.contains_point(point) {
        return SlidesPress::Missed;
    }
    let hit = layout.hit(point);
    let panel = &mut state.editor_ui.slides_panel;
    panel.pressed = hit;
    // Seed hover from the press so a pointer that never sent a move
    // (touch, a synthesized click) can still activate on release.
    panel.hover = hit;
    panel.drag = match hit {
        Some(SlidesPanelTarget::Slide(from)) => Some(SlidesDrag {
            from,
            press_y: point.y,
            pointer_y: point.y,
        }),
        _ => None,
    };
    SlidesPress::Claimed(hit)
}

/// Track the cursor: the hover wash outside a gesture, the carried row
/// during one. Returns whether anything visible changed.
///
/// A drag keeps following the pointer past the list's own edges — a
/// reorder that cancelled the moment the cursor strayed a few pixels
/// below the rail would be unusable.
pub fn cursor_move(state: &mut EditorState, layout: &SlidesPanelLayout, point: Point2D) -> bool {
    let hover = layout.hit(point);
    let panel = &mut state.editor_ui.slides_panel;
    let mut changed = panel.hover != hover;
    panel.hover = hover;
    if let Some(drag) = panel.drag.as_mut() {
        changed |= drag.pointer_y != point.y;
        drag.pointer_y = point.y;
    }
    changed
}

/// Track the cursor over the tab row alone — the hover path while the
/// LAYERS tab owns the rail and there is no slides layout to hit-test
/// against.
pub fn tab_cursor_move(state: &mut EditorState, tabs: &SlidesPanelTabs, point: Point2D) -> bool {
    let hover = tabs.hit(point);
    let panel = &mut state.editor_ui.slides_panel;
    let changed = panel.hover != hover;
    panel.hover = hover;
    changed
}

/// Close the gesture. The host applies whatever comes back.
pub fn release(state: &mut EditorState, layout: &SlidesPanelLayout) -> SlidesRelease {
    let hover = state.editor_ui.slides_panel.hover;
    let panel = &mut state.editor_ui.slides_panel;
    let pressed = panel.pressed.take();
    let drag = panel.drag.take();
    // A press on bare panel chrome armed nothing, so its release has
    // nothing to close.
    let Some(pressed) = pressed else {
        return SlidesRelease::Idle;
    };
    if let Some(drag) = drag.filter(drag_is_live) {
        let slot = layout.insertion_slot(drag.pointer_y);
        return match reorder_target_index(drag.from, slot) {
            Some(to) => SlidesRelease::Reorder {
                from: drag.from,
                to,
            },
            None => SlidesRelease::Cancelled,
        };
    }
    // A click activates only while the cursor is still on what it
    // pressed, the same contract the presenting toolbar uses.
    if hover != Some(pressed) {
        return SlidesRelease::Cancelled;
    }
    match pressed {
        SlidesPanelTarget::ChatTab => SlidesRelease::SelectTab(LeftPanelTab::Chat),
        SlidesPanelTarget::LayersTab => SlidesRelease::SelectTab(LeftPanelTab::Layers),
        SlidesPanelTarget::SlidesTab => SlidesRelease::SelectTab(LeftPanelTab::Slides),
        SlidesPanelTarget::Slide(index) => {
            // Clicking a slide hands the arrows to the list (see `step`).
            state.editor_ui.slides_panel.owns_arrow_keys = true;
            SlidesRelease::Activate(index)
        }
        SlidesPanelTarget::Present => SlidesRelease::Present,
        SlidesPanelTarget::PresentFromStart => SlidesRelease::PresentFromStart,
        SlidesPanelTarget::ExportMenu => {
            let ui = &mut state.editor_ui.slides_panel;
            ui.export_menu_open = !ui.export_menu_open;
            SlidesRelease::ToggleExportMenu
        }
        SlidesPanelTarget::ExportAllSlides => {
            state.editor_ui.slides_panel.close_export_menu();
            queue_deck_pdf_export(state);
            SlidesRelease::ExportAllSlides
        }
        SlidesPanelTarget::ExportSelectedSlides => {
            state.editor_ui.slides_panel.close_export_menu();
            queue_selected_slides_pdf_export(state);
            SlidesRelease::ExportSelectedSlides
        }
    }
}

/// Queue the slide-per-page PDF export for the whole deck.
///
/// The SAME action the TopBar's export dropdown raises for its PDF row
/// (`press_flow::apply_export_quick_row`): set the format, then commit
/// straight to the save picker rather than opening the format/scale
/// dialog, because picking "Export PDF" already IS that choice. Routing
/// through the shared file action is what stops the rail's bar and the
/// TopBar from writing two different PDFs.
fn queue_deck_pdf_export(state: &mut EditorState) {
    use op_editor_core::editor_ui_state::{ExportFormat, FileAction};
    state.editor_ui.export_format = ExportFormat::Pdf;
    state.editor_ui.pending_file_action = Some(FileAction::ExportImageConfirm);
}

/// Queue the slide-per-page PDF for the SELECTED boards only.
///
/// Its own file action rather than the one above plus a flag: the scope
/// belongs to this request, not to the document, so there is nothing for a
/// later export to forget to clear. Which boards those are is resolved
/// host-side at export time from
/// `preview_slideshow::selected_page_boards` — the same rule
/// [`selected_slide_count`] labels the row with, so the file holds exactly
/// the pages the `(N)` promised.
///
/// `export_format` is set too, so the save picker still offers `.pdf` and a
/// later re-open of the export dialog shows the format this actually wrote.
fn queue_selected_slides_pdf_export(state: &mut EditorState) {
    use op_editor_core::editor_ui_state::{ExportFormat, FileAction};
    state.editor_ui.export_format = ExportFormat::Pdf;
    state.editor_ui.pending_file_action = Some(FileAction::ExportDeckPdfSelection);
}

/// Close a press that landed on the tab row while the LAYERS tab owned
/// the rail. Same shape as [`release`], minus everything that needs a
/// slides layout.
pub fn tab_release(state: &mut EditorState) -> SlidesRelease {
    let hover = state.editor_ui.slides_panel.hover;
    let panel = &mut state.editor_ui.slides_panel;
    panel.drag = None;
    let Some(pressed) = panel.pressed.take() else {
        return SlidesRelease::Idle;
    };
    if hover != Some(pressed) {
        return SlidesRelease::Cancelled;
    }
    match pressed {
        SlidesPanelTarget::ChatTab => SlidesRelease::SelectTab(LeftPanelTab::Chat),
        SlidesPanelTarget::LayersTab => SlidesRelease::SelectTab(LeftPanelTab::Layers),
        SlidesPanelTarget::SlidesTab => SlidesRelease::SelectTab(LeftPanelTab::Slides),
        // Nothing else on the panel exists while the Layers tab owns the
        // rail — the action bar is the slides tab's, and so is its menu.
        _ => SlidesRelease::Cancelled,
    }
}

/// Switch tabs. Returns whether the rail changed what it shows.
///
/// Leaving the slides tab drops the pointer bookkeeping with it: a
/// hover or a half-finished drag belonging to a list that is no longer
/// on screen would otherwise wake up when the user came back. Taking
/// the CHAT tab goes through the state-layer entry that owns the
/// one-time width bump.
pub fn select_tab(state: &mut EditorState, tab: LeftPanelTab) -> bool {
    if tab == LeftPanelTab::Chat {
        return state.editor_ui.enter_chat_tab();
    }
    let panel = &mut state.editor_ui.slides_panel;
    if panel.tab == tab {
        return false;
    }
    panel.tab = tab;
    panel.clear_pointer();
    true
}

/// Step the deck with Up / Down once a slide click has handed the list
/// the arrows: pick the slide before or after `active` (the one the
/// camera is on) and scroll its row into view. Returns the slide to frame
/// — the host moves the camera, the same tail a row click runs — or
/// `None` when the arrows still belong to the selection (no slide clicked
/// since the last press elsewhere) or the list is empty.
///
/// The ends clamp rather than wrap, so holding the key stops on the first
/// or last slide and the arrows stay with the list. With no active slide
/// (no board has resolved in the scene yet) the press starts from the
/// first one.
pub fn step(
    state: &mut EditorState,
    layout: &SlidesPanelLayout,
    active: Option<usize>,
    forward: bool,
) -> Option<usize> {
    if !state.editor_ui.slides_panel.owns_arrow_keys {
        return None;
    }
    let last = layout.count.checked_sub(1)?;
    let target = match active {
        None => 0,
        Some(index) if forward => (index + 1).min(last),
        Some(index) => index.saturating_sub(1),
    };
    state.editor_ui.slides_panel.scroll.offset = layout.offset_revealing(target);
    Some(target)
}

/// Scroll the slide list. `None` when the pointer is not over the
/// panel, so the caller keeps looking.
pub fn scroll(
    state: &mut EditorState,
    layout: Option<&SlidesPanelLayout>,
    point: Point2D,
    delta_y: f32,
) -> Option<bool> {
    let layout = layout?;
    if !layout.contains_point(point) {
        return None;
    }
    let max = layout.max_scroll();
    Some(crate::util::scroll_by_max(
        &mut state.editor_ui.slides_panel.scroll,
        -delta_y,
        max,
    ))
}

#[cfg(test)]
#[path = "slides_panel_flow_tests.rs"]
mod slides_panel_flow_tests;

#[cfg(test)]
#[path = "slides_panel_step_tests.rs"]
mod slides_panel_step_tests;

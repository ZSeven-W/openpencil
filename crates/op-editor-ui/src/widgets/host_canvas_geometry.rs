//! The canvas region — the single source of truth for canvas-relative
//! coordinates — plus the hit-tests that must derive from it.
//!
//! Per `crates/CLAUDE.md`'s coordinate invariant, EVERY input path that
//! reasons about the canvas MUST derive its rects from
//! [`canvas_region`]; reusing `LAYER_PANEL_WIDTH` directly is the
//! documented bug (paint collapses `canvas_left` to 0 when the sidebar
//! is closed). Both hosts previously carried byte-identical copies of
//! this math in `widget_host/geometry.rs`, which is exactly the shape of
//! drift the invariant is meant to prevent — so it lives here and each
//! host keeps a thin forwarding method.

use op_editor_core::host_drag_state::{AnchorDragTarget, MarqueeDragState};
use op_editor_core::EditorState;

use crate::layout_scene::LayoutScene;
use crate::widgets::slides_panel_flow;
use crate::widgets::{STATUS_BAR_HEIGHT, TOOLBAR_WIDTH, TOP_BAR_HEIGHT};
use crate::{Point2D, Rect};

/// Breathing room between the floating chrome and the canvas edges, so
/// the pills don't visually touch it (per the 2026-05-10 user note that
/// asked for a little vertical spacing under the chat pill).
pub const AICHAT_INSET_BOTTOM: f32 = 12.0;
pub const AICHAT_INSET_LEFT: f32 = 12.0;
pub const TOOLBAR_INSET_X: f32 = 12.0;
pub const TOOLBAR_INSET_Y: f32 = 12.0;
pub const STATUS_INSET: f32 = 16.0;
/// Width of the composer-only card docked at the canvas floor. Wide
/// enough for a sentence and the control row, narrow enough that it
/// never reads as a panel covering the design.
pub const COMPOSER_CARD_W: f32 = 420.0;
/// Below this the canvas cannot hold the card at all.
const AI_CHAT_MINIMIZED_MIN_WIDTH_REF: f32 = 240.0;

/// Placement of the minimized AI chat bar inside the canvas region
/// `(cx0, cy0, cw, ch)`.
///
/// **Minimizing changes the panel's height, never its width.** `width` is
/// the expanded panel's width, resolved by the host from the one source it
/// uses for the expanded rect too, and `panel_position` is the position a
/// drag left behind. Both are threaded through so the bar's left and right
/// edges land exactly where the expanded panel's did — the bar used to
/// carry a width constant of its own, which is why collapsing a resized
/// panel visibly jumped its edges inward.
///
/// Vertically the bar still hugs the canvas floor: a minimized panel is a
/// dock, not a floating window, so it drops the top half of the anchor and
/// the y of a dragged position. Returns `None` when the canvas cannot hold
/// the narrowest bar, matching the expanded panel's "too small to place"
/// contract.
pub fn minimized_chat_bar_rect(
    anchor: op_editor_core::ChatAnchor,
    width: f32,
    panel_position: Option<(f32, f32)>,
    cx0: f32,
    cy0: f32,
    cw: f32,
    ch: f32,
) -> Option<Rect> {
    use crate::widgets::{AI_CHAT_MINIMIZED_HEIGHT, AI_CHAT_MINIMIZED_MIN_WIDTH};
    use op_editor_core::ChatAnchor;

    let available_w = cw - AICHAT_INSET_LEFT - AICHAT_INSET_BOTTOM;
    let bar_w = width.min(available_w);
    if bar_w < AI_CHAT_MINIMIZED_MIN_WIDTH || ch <= AI_CHAT_MINIMIZED_HEIGHT + 16.0 {
        return None;
    }
    let x = match panel_position {
        // The expanded panel sits wherever the drag left it, so the bar does
        // too — anything else slides sideways on collapse.
        Some((x, _)) if bar_w >= width => x,
        _ => match anchor {
            ChatAnchor::TopLeft | ChatAnchor::BottomLeft => cx0 + AICHAT_INSET_LEFT,
            ChatAnchor::TopRight | ChatAnchor::BottomRight => {
                cx0 + cw - bar_w - AICHAT_INSET_BOTTOM
            }
        },
    };
    Some(Rect {
        origin: Point2D::new(x, cy0 + ch - AI_CHAT_MINIMIZED_HEIGHT - AICHAT_INSET_BOTTOM),
        size: Point2D::new(bar_w, AI_CHAT_MINIMIZED_HEIGHT),
    })
}

/// Phone app bar height. The shell translates the usable viewport below
/// the safe area before the shared editor chrome is painted.
pub const MOBILE_APP_BAR_HEIGHT: f32 = 52.0;
/// Tablet app bar height.
pub const TABLET_APP_BAR_HEIGHT: f32 = 56.0;
/// Phone bottom tool dock height.
pub const MOBILE_DOCK_HEIGHT: f32 = 60.0;
/// Floating tablet tool dock height.
pub const TABLET_DOCK_HEIGHT: f32 = 64.0;
pub const TABLET_DOCK_BOTTOM_INSET: f32 = 12.0;
pub const TABLET_LAYER_WIDTH: f32 = 256.0;
pub const TABLET_PROPERTY_WIDTH: f32 = 360.0;
pub const TABLET_PANEL_INSET: f32 = 12.0;

/// The compact app bar (sheet layouts).
pub fn mobile_app_bar_rect(viewport_w: f32) -> Rect {
    Rect {
        origin: Point2D::new(0.0, 0.0),
        size: Point2D::new(viewport_w, MOBILE_APP_BAR_HEIGHT),
    }
}

/// App bar used by native touch chrome. Medium/Expanded get a slightly
/// taller tablet bar; Compact keeps the tighter phone metric.
pub fn touch_app_bar_rect(state: &EditorState, viewport_w: f32) -> Rect {
    let height = touch_app_bar_height(state);
    Rect {
        origin: Point2D::new(0.0, 0.0),
        size: Point2D::new(viewport_w, height),
    }
}

pub fn touch_app_bar_height(state: &EditorState) -> f32 {
    if state.editor_ui.compact_layout() {
        MOBILE_APP_BAR_HEIGHT
    } else {
        TABLET_APP_BAR_HEIGHT
    }
}

/// The bottom tool dock (sheet layouts).
pub fn mobile_dock_rect(viewport_w: f32, viewport_h: f32) -> Rect {
    Rect {
        origin: Point2D::new(0.0, viewport_h - MOBILE_DOCK_HEIGHT),
        size: Point2D::new(viewport_w, MOBILE_DOCK_HEIGHT),
    }
}

/// Bottom tools are edge-to-edge only on phones. Tablet windows use a
/// centered floating dock, leaving the canvas and side panels visually
/// continuous instead of adding a second full-width bar.
pub fn touch_dock_rect(state: &EditorState, viewport_w: f32, viewport_h: f32) -> Rect {
    if state.editor_ui.compact_layout() {
        return mobile_dock_rect(viewport_w, viewport_h);
    }
    let preferred_width = if state.editor_ui.medium_layout() {
        360.0_f32
    } else {
        400.0_f32
    };
    let (canvas_x, _, canvas_w, _) = canvas_region(state, viewport_w, viewport_h);
    let width = preferred_width.min((canvas_w - TABLET_PANEL_INSET * 2.0).max(0.0));
    Rect {
        origin: Point2D::new(
            canvas_x + (canvas_w - width) / 2.0,
            (viewport_h - TABLET_DOCK_HEIGHT - TABLET_DOCK_BOTTOM_INSET).max(0.0),
        ),
        size: Point2D::new(width, TABLET_DOCK_HEIGHT.min(viewport_h.max(0.0))),
    }
}

pub fn touch_dock_bottom_gap(state: &EditorState) -> f32 {
    if state.editor_ui.native_touch_dock {
        0.0
    } else if state.editor_ui.compact_layout() {
        MOBILE_DOCK_HEIGHT
    } else {
        TABLET_DOCK_HEIGHT + TABLET_DOCK_BOTTOM_INSET * 2.0
    }
}

pub fn tablet_layer_width(state: &EditorState) -> f32 {
    state
        .editor_ui
        .layer_panel_width
        .clamp(TABLET_LAYER_WIDTH, 280.0)
}

pub fn tablet_property_width(state: &EditorState) -> f32 {
    state
        .editor_ui
        .property_panel_width
        .clamp(TABLET_PROPERTY_WIDTH, 384.0)
}

/// Whether the generation workspace currently owns the layout: its
/// docked chat column IS the left panel (the rail's own tab row is not
/// shown while the workspace header/toolbar replace the TopBar), and
/// the dock's open/width read the shared `sidebar_open` /
/// `layer_panel_width`. Touch chrome never docks — the workspace is a
/// desktop-mode surface.
pub fn workspace_docked(state: &EditorState) -> bool {
    state.editor_ui.workspace.visible && !state.editor_ui.touch_chrome()
}

/// Where a column-pinned chat panel sits, when it is pinned at all.
///
/// ONE answer for the two columns that can own the chat — the
/// workspace's dock and the professional editor's Chat tab — resolved
/// here so `ai_chat_rect` on either host is a routing decision, never
/// a second copy of the geometry. That second copy is exactly how the
/// two left columns drifted apart before they were folded into one
/// panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinnedChat {
    /// Pinned into the column at this rect.
    At(Rect),
    /// Pinned into a column that is currently closed — no chat at all.
    /// Distinct from "not pinned" so a pinned chat never falls back to
    /// its floating placement just because the panel was shut.
    Closed,
    /// The rail is showing another tab: only the composer appears, as a
    /// card docked at the canvas floor. Its height is the caller's to
    /// resolve (it depends on draft length, chips and focus), so this
    /// carries the card's left / bottom / width and the caller finishes
    /// it.
    Composer { x: f32, bottom: f32, width: f32 },
}

/// The pinned chat's placement, or `None` when the chat is not
/// column-pinned (touch chrome hosts it as a sheet; anything else
/// keeps its ordinary floating geometry).
///
/// The workspace branch ignores the rail's tab: while the workspace is
/// up the dock IS the chat's home. The professional branch asks the
/// flow whether the Chat tab owns the rail, and the rect is the rail's
/// body below the tab row — the same subtraction the Layers tree's
/// rows start from.
///
/// When ANOTHER tab owns the rail the chat is simply not pinned, and
/// keeps its ordinary floating placement: the Chat tab is a new HOME
/// for the conversation, not a retirement of the floating panel, so
/// exactly one of the two shows at a time and nothing a user relies on
/// (drag, minimize, anchor) disappears with this change. Once the Chat
/// tab IS the home, though, shutting the rail or starting a
/// presentation means no chat at all — never a panel drifting back
/// over the canvas the user just cleared.
pub fn pinned_chat(state: &EditorState, viewport_w: f32, viewport_h: f32) -> Option<PinnedChat> {
    let ui = &state.editor_ui;
    if ui.touch_chrome() {
        return None;
    }
    if ui.workspace.visible {
        // Narrow window: the chat is a drawer over the canvas, at its
        // settled (open) rect — the host slides the paint, not the hits.
        if ui.workspace.drawer_mode {
            return Some(if ui.workspace.drawer_open {
                PinnedChat::At(Rect::xywh(
                    0.0,
                    op_editor_core::WORKSPACE_HEADER_H,
                    ui.workspace_drawer_width(viewport_w),
                    (viewport_h - op_editor_core::WORKSPACE_HEADER_H).max(0.0),
                ))
            } else {
                PinnedChat::Closed
            });
        }
        return if ui.sidebar_open {
            Some(PinnedChat::At(Rect::xywh(
                0.0,
                op_editor_core::WORKSPACE_HEADER_H,
                ui.layer_panel_width,
                (viewport_h - op_editor_core::WORKSPACE_HEADER_H).max(0.0),
            )))
        } else {
            Some(PinnedChat::Closed)
        };
    }
    if ui.chat_composer_only() {
        let (cx0, cy0, cw, ch) = canvas_region(state, viewport_w, viewport_h);
        if ui.composer_collapsed {
            let size = 36.0;
            if cw < size + AICHAT_INSET_LEFT || ch < size + AICHAT_INSET_BOTTOM {
                return Some(PinnedChat::Closed);
            }
            return Some(PinnedChat::At(Rect::xywh(
                cx0 + AICHAT_INSET_LEFT,
                cy0 + ch - AICHAT_INSET_BOTTOM - size,
                size,
                size,
            )));
        }
        let width = COMPOSER_CARD_W.min((cw - AICHAT_INSET_LEFT * 2.0).max(0.0));
        if width < AI_CHAT_MINIMIZED_MIN_WIDTH_REF {
            return Some(PinnedChat::Closed);
        }
        return Some(PinnedChat::Composer {
            x: cx0 + AICHAT_INSET_LEFT,
            bottom: cy0 + ch - AICHAT_INSET_BOTTOM,
            width,
        });
    }
    if !slides_panel_flow::chat_tab_active(state) {
        return None;
    }
    if ui.preview.mode || !ui.sidebar_open {
        return Some(PinnedChat::Closed);
    }
    let panel = layer_panel_rect(state, viewport_h);
    Some(PinnedChat::At(slides_panel_flow::layers_content_rect(
        state, panel,
    )))
}

/// Top-left of the canvas region in viewport-logical px. Collapses to
/// `x = 0` when the sidebar is closed — the whole point of the
/// invariant. In mobile layout the rails overlay the canvas, so the
/// canvas always spans the full viewport width, and the top edge sits
/// below the compact app bar (never the hidden desktop bar).
///
/// While the workspace is docked, the canvas starts at the dock edge —
/// which is the LEFT PANEL's edge (`layer_panel_width`, 0 when the
/// panel is closed) — below the workspace header + toolbar.
pub fn canvas_origin(state: &EditorState) -> (f32, f32) {
    if immersive_preview(state) && !state.editor_ui.touch_chrome() {
        return (0.0, TOP_BAR_HEIGHT);
    }
    editing_origin(state)
}

pub fn canvas_preview_active(state: &EditorState) -> bool {
    state.editor_ui.preview.mode
        && state.editor_ui.preview.device == Some(op_editor_core::PreviewDeviceKind::Canvas)
        && state.preview_slideshow().is_none()
}

pub fn immersive_preview(state: &EditorState) -> bool {
    state.editor_ui.preview.mode
        && (state.preview_slideshow().is_some()
            || (!state.editor_ui.touch_chrome() && !workspace_docked(state)))
}

fn editing_origin(state: &EditorState) -> (f32, f32) {
    if state.editor_ui.works_reader_visible() {
        // The reader's stage: left-anchored under its header in every
        // form (phone, tablet portrait, tablet landscape).
        return (
            0.0,
            crate::widgets::works_reader::reader_header_h(&state.editor_ui),
        );
    }
    if workspace_docked(state) {
        // A drawer overlays the canvas instead of pushing it.
        let dock_x = if state.editor_ui.sidebar_open && !state.editor_ui.workspace.drawer_mode {
            state.editor_ui.layer_panel_width
        } else {
            0.0
        };
        return (
            dock_x,
            op_editor_core::WORKSPACE_HEADER_H + op_editor_core::WORKSPACE_TOOLBAR_H,
        );
    }
    let cx0 = if state.editor_ui.sidebar_open
        && (!state.editor_ui.touch_chrome() || state.editor_ui.expanded_touch_layout())
    {
        if state.editor_ui.expanded_touch_layout() {
            tablet_layer_width(state)
        } else {
            state.editor_ui.layer_panel_width
        }
    } else {
        0.0
    };
    let top = if state.editor_ui.touch_chrome() {
        touch_app_bar_height(state)
    } else {
        TOP_BAR_HEIGHT
    };
    (cx0, top)
}

/// Canvas region `(x, y, w, h)` in viewport-logical px. The right rail
/// only reserves width while it is actually visible, and both extents
/// clamp at zero so a viewport narrower than the rails can't produce a
/// negative-size rect. While the workspace is docked there is no right
/// rail, and the presentation family's deck strip reserves the bottom.
pub fn canvas_region(
    state: &EditorState,
    viewport_w: f32,
    viewport_h: f32,
) -> (f32, f32, f32, f32) {
    if immersive_preview(state) && !state.editor_ui.touch_chrome() {
        return (
            0.0,
            TOP_BAR_HEIGHT,
            viewport_w,
            (viewport_h - TOP_BAR_HEIGHT).max(0.0),
        );
    }
    editing_region(state, viewport_w, viewport_h)
}

pub fn editing_region(
    state: &EditorState,
    viewport_w: f32,
    viewport_h: f32,
) -> (f32, f32, f32, f32) {
    let (x, y, w, h) = canvas_region_with_timeline(state, viewport_w, viewport_h);
    (x, y, w, h - motion_timeline_height(state, h))
}

/// The motion timeline panel, docked along the bottom of the canvas area;
/// `None` while it is closed or the editor is not showing the canvas.
/// [`canvas_region`] already leaves this strip out.
pub fn motion_timeline_rect(state: &EditorState, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
    let (x, y, w, h) = canvas_region_with_timeline(state, viewport_w, viewport_h);
    let panel_h = motion_timeline_height(state, h);
    (panel_h > 0.0).then(|| Rect::xywh(x, y + h - panel_h, w, panel_h))
}

/// Whether the timeline panel takes its strip: open, in the desktop
/// editor, not in Preview.
pub fn motion_timeline_shown(state: &EditorState) -> bool {
    state.editor_ui.motion_timeline.open && motion_timeline_available(state)
}

/// Whether the timeline could show here (the StatusBar offers its toggle
/// only then): the desktop editor, not Preview, the works reader or a
/// docked workspace.
pub fn motion_timeline_available(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    !ui.preview.mode && !ui.touch_chrome() && !ui.works_reader_visible() && !workspace_docked(state)
}

/// The panel's height inside a canvas area `full_h` tall: its own height,
/// but never more than 60% of the area, so the canvas stays usable.
fn motion_timeline_height(state: &EditorState, full_h: f32) -> f32 {
    if !motion_timeline_shown(state) {
        return 0.0;
    }
    state
        .editor_ui
        .motion_timeline
        .height
        .min(full_h * 0.6)
        .max(0.0)
}

/// The canvas area before the timeline panel takes its strip.
fn canvas_region_with_timeline(
    state: &EditorState,
    viewport_w: f32,
    viewport_h: f32,
) -> (f32, f32, f32, f32) {
    if state.editor_ui.works_reader_visible() {
        use crate::widgets::works_reader::{
            reader_chat_open, reader_paged_for, reader_stage_rect_for, ReaderForm,
        };
        let stage = reader_stage_rect_for(
            ReaderForm::for_ui(&state.editor_ui, viewport_w, viewport_h),
            viewport_w,
            viewport_h,
            reader_paged_for(state),
            reader_chat_open(&state.editor_ui),
        );
        return (stage.origin.x, stage.origin.y, stage.size.x, stage.size.y);
    }
    let (canvas_left, canvas_top) = editing_origin(state);
    if workspace_docked(state) {
        let workspace = &state.editor_ui.workspace;
        let strip_h = if crate::widgets::workspace_surface::family_has_strip(workspace.family) {
            op_editor_core::WORKSPACE_DECK_STRIP_H
        } else {
            0.0
        };
        let canvas_w = (viewport_w - canvas_left).max(0.0);
        let canvas_h = (viewport_h - canvas_top - strip_h).max(0.0);
        return (canvas_left, canvas_top, canvas_w, canvas_h);
    }
    let reserve_property = state.right_rail_visible()
        && (!state.editor_ui.touch_chrome() || state.editor_ui.expanded_touch_layout());
    let canvas_right = if reserve_property {
        viewport_w
            - if state.editor_ui.expanded_touch_layout() {
                tablet_property_width(state)
            } else {
                state.editor_ui.property_panel_width
            }
    } else {
        viewport_w
    };
    let canvas_w = (canvas_right - canvas_left).max(0.0);
    let bottom_gap = if state.editor_ui.touch_chrome() {
        touch_dock_bottom_gap(state)
    } else {
        0.0
    };
    let canvas_h = (viewport_h - canvas_top - bottom_gap).max(0.0);
    (canvas_left, canvas_top, canvas_w, canvas_h)
}

/// [`canvas_region`] as a `Rect` — the form the `CanvasViewport` paint
/// and the `AlignToolbar` placement both want.
pub fn canvas_rect(state: &EditorState, viewport_w: f32, viewport_h: f32) -> Rect {
    let (x, y, w, h) = canvas_region(state, viewport_w, viewport_h);
    Rect {
        origin: Point2D::new(x, y),
        size: Point2D::new(w, h),
    }
}

/// Left rail. Callers gate on `editor_ui.sidebar_open` themselves — this
/// returns the rect the panel WOULD occupy.
pub fn layer_panel_rect(state: &EditorState, viewport_h: f32) -> Rect {
    if state.editor_ui.medium_layout() {
        let top = touch_app_bar_height(state) + 8.0;
        let height = (viewport_h - top - TABLET_PANEL_INSET).max(0.0);
        return Rect {
            origin: Point2D::new(TABLET_PANEL_INSET, top),
            size: Point2D::new(tablet_layer_width(state), height),
        };
    }
    if state.editor_ui.expanded_touch_layout() {
        let top = touch_app_bar_height(state);
        return Rect {
            origin: Point2D::new(0.0, top),
            size: Point2D::new(tablet_layer_width(state), (viewport_h - top).max(0.0)),
        };
    }
    Rect {
        origin: Point2D::new(0.0, TOP_BAR_HEIGHT),
        size: Point2D::new(
            state.editor_ui.layer_panel_width,
            (viewport_h - TOP_BAR_HEIGHT).max(0.0),
        ),
    }
}

/// Right rail. Callers gate on the panel actually resolving for the
/// current selection — this returns the rect it WOULD occupy. In mobile
/// layout the panel becomes a bottom sheet: full-width, ~45% of the
/// viewport height, anchored to the bottom edge.
pub fn property_panel_rect(state: &EditorState, viewport_w: f32, viewport_h: f32) -> Rect {
    let width = state.editor_ui.property_panel_width;
    if state.editor_ui.compact_layout() {
        let max_h = (viewport_h - touch_app_bar_height(state)).max(0.0);
        let min_h = 280.0_f32.min(max_h);
        let sheet_h = (viewport_h * 0.58).clamp(min_h, max_h);
        Rect {
            origin: Point2D::new(0.0, viewport_h - sheet_h),
            size: Point2D::new(viewport_w, sheet_h),
        }
    } else if state.editor_ui.medium_layout() {
        let top = touch_app_bar_height(state) + 8.0;
        let panel_w = tablet_property_width(state).min((viewport_w - 24.0).max(0.0));
        Rect {
            origin: Point2D::new(viewport_w - panel_w - TABLET_PANEL_INSET, top),
            size: Point2D::new(panel_w, (viewport_h - top - TABLET_PANEL_INSET).max(0.0)),
        }
    } else if state.editor_ui.expanded_touch_layout() {
        let top = touch_app_bar_height(state);
        let panel_w = tablet_property_width(state);
        Rect {
            origin: Point2D::new(viewport_w - panel_w, top),
            size: Point2D::new(panel_w, (viewport_h - top).max(0.0)),
        }
    } else {
        Rect {
            origin: Point2D::new(viewport_w - width, TOP_BAR_HEIGHT),
            size: Point2D::new(width, (viewport_h - TOP_BAR_HEIGHT).max(0.0)),
        }
    }
}

/// The mobile bottom-sheet drag handle (a short rounded bar centered on
/// the sheet's top edge).
pub fn mobile_sheet_handle_rect(sheet: Rect) -> Rect {
    const HANDLE_W: f32 = 36.0;
    const HANDLE_H: f32 = 4.0;
    Rect {
        origin: Point2D::new(
            sheet.origin.x + (sheet.size.x - HANDLE_W) / 2.0,
            sheet.origin.y + 8.0,
        ),
        size: Point2D::new(HANDLE_W, HANDLE_H),
    }
}

/// The mobile bottom-sheet close button (top-right corner of the sheet).
pub fn mobile_sheet_close_rect(sheet: Rect) -> Rect {
    const CLOSE: f32 = 28.0;
    Rect {
        origin: Point2D::new(
            sheet.origin.x + sheet.size.x - CLOSE - 10.0,
            sheet.origin.y + 10.0,
        ),
        size: Point2D::new(CLOSE, CLOSE),
    }
}

/// Floating vertical toolbar, inset from the canvas top-left. `toolbar_h`
/// comes from the widget's own layout pass (it depends on how many tool
/// slots are live), which is why it is a parameter rather than derived.
pub fn toolbar_rect(state: &EditorState, toolbar_h: f32) -> Rect {
    let (canvas_left, canvas_top) = canvas_origin(state);
    Rect {
        origin: Point2D::new(canvas_left + TOOLBAR_INSET_X, canvas_top + TOOLBAR_INSET_Y),
        size: Point2D::new(TOOLBAR_WIDTH, toolbar_h),
    }
}

/// Whether the canvas is wide enough to float the toolbar without it
/// covering the whole band. Below this the hosts skip painting it.
pub fn toolbar_fits(canvas_w: f32) -> bool {
    canvas_w > TOOLBAR_WIDTH + TOOLBAR_INSET_X * 2.0
}

/// Intrinsic height of the floating tool column — the widget's own
/// layout pass, which depends on how many tool slots are live. Both
/// hosts used to re-spell this `LayoutCx` dance at every hit-test site.
pub fn toolbar_layout_height(state: &EditorState) -> f32 {
    use crate::widgets::{LayoutCx, Toolbar, Widget};
    Toolbar::for_editor(state)
        .layout(&LayoutCx {
            available_width: TOOLBAR_WIDTH,
            dpi: 1.0,
        })
        .rect
        .size
        .y
}

/// [`toolbar_rect`] measured against the live [`toolbar_layout_height`]
/// — the form every hit-test / hover site wants (paint already has the
/// height in hand from its own layout pass).
pub fn toolbar_rect_for(state: &EditorState) -> Rect {
    toolbar_rect(state, toolbar_layout_height(state))
}

/// Bottom-right floating StatusBar pill. `None` when the canvas is too
/// narrow to float it — the hosts' paint guard and their event-time
/// hit-test must agree, so both read this one answer.
pub fn status_bar_rect(state: &EditorState, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
    if state.editor_ui.preview.mode && !canvas_preview_active(state) {
        return None;
    }
    let (canvas_left, canvas_top, canvas_w, canvas_h) =
        canvas_region(state, viewport_w, viewport_h);
    let width = crate::widgets::status_bar::fitted_width(state, canvas_w - STATUS_INSET * 2.0);
    if canvas_w <= width + STATUS_INSET * 2.0 {
        return None;
    }
    let canvas_right = canvas_left + canvas_w;
    Some(Rect {
        origin: Point2D::new(
            canvas_right - width - STATUS_INSET,
            canvas_top + canvas_h - STATUS_BAR_HEIGHT - STATUS_INSET,
        ),
        size: Point2D::new(width, STATUS_BAR_HEIGHT),
    })
}

/// Screen-space rect of a live marquee drag, normalized so either drag
/// direction yields a positive-size rect. `None` below 1 px on either
/// axis — a sub-pixel band would paint as a stray hairline.
pub fn marquee_rect(m: &MarqueeDragState) -> Option<Rect> {
    let w = (m.current_screen_x - m.start_screen_x).abs();
    let h = (m.current_screen_y - m.start_screen_y).abs();
    if w < 1.0 || h < 1.0 {
        return None;
    }
    Some(Rect {
        origin: Point2D::new(
            m.start_screen_x.min(m.current_screen_x),
            m.start_screen_y.min(m.current_screen_y),
        ),
        size: Point2D::new(w, h),
    })
}

/// Whether `(x, y)` is inside the canvas region (inclusive of its
/// edges, matching the paint clip).
pub fn over_canvas(state: &EditorState, x: f32, y: f32, viewport_w: f32, viewport_h: f32) -> bool {
    let (cx0, cy0, cw, ch) = canvas_region(state, viewport_w, viewport_h);
    x >= cx0 && x <= cx0 + cw && y >= cy0 && y <= cy0 + ch
}

/// Screen → document point through the canvas region, WITHOUT the
/// region bound-check.
///
/// Every path that has already established it owns the gesture — a pen
/// session in flight, an anchor / handle drag, a shape-create drag, a
/// press that passed its own `over_canvas` guard — needs the document
/// point even when the cursor has wandered off the region, so it must
/// not go through [`canvas_doc_point`]'s `None`. Both hosts used to
/// re-spell the `(x - cx0, y - cy0)` offset inline at ~10 sites, which
/// is exactly the drift the coordinate invariant forbids.
pub fn canvas_doc_point_unclamped(state: &EditorState, x: f32, y: f32) -> Point2D {
    let (cx0, cy0) = canvas_origin(state);
    state.viewport.to_document(Point2D::new(x - cx0, y - cy0))
}

/// Screen → document point through the canvas region. `None` when the
/// point is outside the region.
pub fn canvas_doc_point(
    state: &EditorState,
    x: f32,
    y: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<Point2D> {
    over_canvas(state, x, y, viewport_w, viewport_h)
        .then(|| canvas_doc_point_unclamped(state, x, y))
}

/// Document point at the centre of the canvas region — where "insert
/// this here" actions (Component-Browser insert, clipboard paste,
/// dropped file) place their content.
pub fn canvas_centre_doc_point(state: &EditorState, viewport_w: f32, viewport_h: f32) -> Point2D {
    let (_cx0, _cy0, cw, ch) = canvas_region(state, viewport_w, viewport_h);
    state.viewport.to_document(Point2D::new(cw / 2.0, ch / 2.0))
}

/// 8 screen-px grab radius (TS `PATH_CONTROL_HIT_RADIUS`), squared and
/// expressed in doc space so the comparison stays multiplication-only.
fn grab_radius_sq(zoom: f32) -> f32 {
    64.0 / (zoom * zoom)
}

/// Hit-test the selected Path node's anchors / bezier handles at screen
/// point `(x, y)`. Returns `(node id, anchor index, what was grabbed)`.
///
/// Handles hit-test before anchors — TS `hitTestPathControl` walks
/// handleOut → handleIn across all anchors first
/// (`skia-hit-handlers.ts:136-159`). Ghost (unset) handles are grabbable
/// only with the Pen tool; the Select-tool editor shows existing handles
/// only (TS overlay parity).
pub fn path_anchor_hit(
    state: &EditorState,
    scene: &LayoutScene,
    x: f32,
    y: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> Option<(String, usize, AnchorDragTarget)> {
    use crate::layout_scene::NodeKind;
    use crate::widgets::path_handle_positions;
    use op_editor_core::pen::PathHandleSide;

    if !matches!(
        state.tool,
        op_editor_core::Tool::Pen | op_editor_core::Tool::Select
    ) {
        return None;
    }
    if state.selection_count() != 1 {
        return None;
    }
    let sel = state.selection.anchor.as_str().to_string();
    let node = scene.active_page()?.find(&sel)?;
    if !matches!(node.kind, NodeKind::Path) {
        return None;
    }
    let (cx0, cy0, _cw, _ch) = canvas_region(state, viewport_w, viewport_h);
    let zoom = state.viewport.zoom.max(0.0001);
    let canvas_local = Point2D::new(x - cx0, y - cy0);
    let mut doc = state.viewport.to_document(canvas_local);
    // Un-rotate the cursor into the node's local frame — handle
    // positions are stored unrotated but the path paints rotated.
    if node.rotation.abs() > f32::EPSILON {
        let b: Rect = node.aggregate_bounds();
        let centre = Point2D::new(b.origin.x + b.size.x / 2.0, b.origin.y + b.size.y / 2.0);
        doc = crate::widgets::rotate_point(doc, centre, -node.rotation);
    }
    let r2 = grab_radius_sq(zoom);
    let hit = |p: Point2D| (doc.x - p.x).powi(2) + (doc.y - p.y).powi(2) <= r2;
    let pen_tool = matches!(state.tool, op_editor_core::Tool::Pen);
    for (i, a) in node.path_anchors.iter().enumerate() {
        let (hin, hout) = path_handle_positions(a, zoom);
        if (a.handle_out.is_some() || pen_tool) && hit(hout) {
            return Some((
                sel.clone(),
                i,
                AnchorDragTarget::Handle(PathHandleSide::Out),
            ));
        }
        if (a.handle_in.is_some() || pen_tool) && hit(hin) {
            return Some((sel.clone(), i, AnchorDragTarget::Handle(PathHandleSide::In)));
        }
    }
    for (i, a) in node.path_anchors.iter().enumerate() {
        if hit(a.pos) {
            return Some((sel.clone(), i, AnchorDragTarget::Anchor));
        }
    }
    // Paths without resolved anchor data fall back to `points`.
    if node.path_anchors.is_empty() {
        for (i, p) in node.points.iter().enumerate() {
            if hit(*p) {
                return Some((sel.clone(), i, AnchorDragTarget::Anchor));
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "host_canvas_geometry_timeline_tests.rs"]
mod timeline_tests;

//! Shared floating Icon-Picker panel press transition flow.
//!
//! Single-sources `IconPickerHit` resolution, remote SVG lookup, replace vs
//! insert dispatch, and load-more pagination queueing that were previously
//! duplicated across `op-host-native` and `op-host-web`.

use op_editor_core::{CollabUnsupportedFeature, EditorState, IconifyLoadMoreRequest};

use crate::widgets::{IconPickerHit, IconPickerPanel, ICONIFY_LOAD_MORE_LIMIT};
use crate::{Point2D, Rect};

/// Outcome of hit-testing a press against the floating Icon-Picker panel.
#[derive(Debug, Clone, PartialEq)]
pub enum IconPickerPressOutcome {
    /// Press missed the panel; continue down the hit-test stack.
    Miss,
    /// Pure UI state updated in-place (Close / LoadMore).
    Consumed,
    /// Host begins a panel header drag with `(grab_dx, grab_dy)`.
    StartDrag { grab_dx: f32, grab_dy: f32 },
    /// Host must gate the document mutation for `feature`, then call
    /// [`apply_select_icon`] with the canvas size.
    SelectIcon {
        collection: String,
        name: String,
        replace_selection: bool,
        feature: CollabUnsupportedFeature,
    },
    /// Blank click inside the panel; host blurs focused chrome text inputs.
    BlurInputs,
}

/// Hit-test the Icon-Picker panel and apply non-mutating UI transitions.
pub fn apply_press(
    state: &mut EditorState,
    panel_rect: Rect,
    point: Point2D,
) -> IconPickerPressOutcome {
    let Some((hit, pressed)) = IconPickerPanel::for_editor(state).and_then(|panel| {
        Some((
            panel.hit_test(panel_rect, point)?,
            panel.hover_at(panel_rect, point),
        ))
    }) else {
        return IconPickerPressOutcome::Miss;
    };
    state.editor_ui.icon_picker.pressed = pressed;
    match hit {
        IconPickerHit::Close => {
            state.editor_ui.close_icon_picker();
            IconPickerPressOutcome::Consumed
        }
        IconPickerHit::DragHeader => IconPickerPressOutcome::StartDrag {
            grab_dx: point.x - panel_rect.origin.x,
            grab_dy: point.y - panel_rect.origin.y,
        },
        IconPickerHit::SelectIcon { collection, name } => {
            let replace_selection = state.editor_ui.icon_picker_replace_selection;
            let feature = if replace_selection {
                CollabUnsupportedFeature::NodeReplacement
            } else {
                CollabUnsupportedFeature::UnsupportedNodeKind
            };
            IconPickerPressOutcome::SelectIcon {
                collection,
                name,
                replace_selection,
                feature,
            }
        }
        IconPickerHit::LoadMore => {
            queue_load_more(state);
            IconPickerPressOutcome::Consumed
        }
        IconPickerHit::Inside => IconPickerPressOutcome::BlurInputs,
    }
}

/// Apply an icon selection after the host verifies collaboration permissions.
/// Returns `true` when the document mutated.
pub fn apply_select_icon(
    state: &mut EditorState,
    collection: &str,
    name: &str,
    replace_selection: bool,
    canvas_width: f32,
    canvas_height: f32,
) -> bool {
    if replace_selection {
        let svg_path = state
            .editor_ui
            .icon_picker_remote
            .icons
            .iter()
            .find(|i| i.collection == collection && i.name == name)
            .map(|i| i.d.clone())
            .or_else(|| {
                crate::widgets::icon_catalog::lookup_icon(collection, name)
                    .map(|icon| icon.d.clone())
            });
        state.replace_selected_icon(name, collection, svg_path.as_deref())
    } else {
        let doc = state
            .viewport
            .to_document(Point2D::new(canvas_width / 2.0, canvas_height / 2.0));
        let svg_path = state
            .editor_ui
            .icon_picker_remote
            .icons
            .iter()
            .find(|i| i.collection == collection && i.name == name)
            .map(|i| i.d.clone());
        let inserted = state.insert_icon_node_at(
            name,
            collection,
            svg_path.as_deref(),
            doc.x as f64,
            doc.y as f64,
        );
        state.editor_ui.close_icon_picker();
        inserted.is_some()
    }
}

/// Queue the next Iconify pagination request for the current search query.
pub fn queue_load_more(state: &mut EditorState) {
    let ui = &mut state.editor_ui;
    let query = ui.icon_picker_search.trim().to_lowercase();
    if !query.is_empty() && !ui.icon_picker_remote.loading {
        let start = if ui.icon_picker_remote.query == query {
            ui.icon_picker_remote.next_start
        } else {
            ui.icon_picker_remote = Default::default();
            0
        };
        ui.icon_picker_remote.query = query.clone();
        ui.icon_picker_remote.loading = true;
        ui.icon_picker_remote.error = None;
        ui.icon_picker_load_more_request = Some(IconifyLoadMoreRequest {
            query,
            start,
            limit: ICONIFY_LOAD_MORE_LIMIT,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_picker_returns_miss_and_load_more_queues_query() {
        let mut state = EditorState::starter();
        let rect = Rect::xywh(50.0, 50.0, 320.0, 400.0);
        assert_eq!(
            apply_press(&mut state, rect, Point2D::new(100.0, 100.0)),
            IconPickerPressOutcome::Miss
        );

        state.editor_ui.icon_picker_search = "  Arrow ".into();
        queue_load_more(&mut state);
        let req = state
            .editor_ui
            .icon_picker_load_more_request
            .as_ref()
            .expect("load-more queued");
        assert_eq!(req.query, "arrow");
        assert_eq!(req.start, 0);
        assert!(state.editor_ui.icon_picker_remote.loading);
    }
}

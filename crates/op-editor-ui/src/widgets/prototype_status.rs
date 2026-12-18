use super::*;
use crate::widgets::editor_state_ext::translate;
use op_editor_core::{EditorState, StatusBarButton as Button};

pub(super) const CONNECTION_WIDTH: f32 = 54.;
const MENU_WIDTH: f32 = 208.;
const ROW_HEIGHT: f32 = 30.;
const MENU_HEIGHT: f32 = ROW_HEIGHT * ACTIONS.len() as f32 + 14.;
const ACTIONS: [Button; 5] = [
    Button::ShowJumps,
    Button::ShowNotes,
    Button::ScaleFlowLabels,
    Button::ShowAll,
    Button::HideAll,
];

pub(super) struct ConnectionControls {
    visibility: ConnectionVisibility,
    open: bool,
    scale_labels: bool,
    labels: [&'static str; ACTIONS.len()],
}

fn centers(rect: Rect) -> [Point2D; 2] {
    let left = StatusBar::timeline_x(rect) - CONNECTION_WIDTH;
    let middle = rect.origin.y + rect.size.y / 2.;
    [
        Point2D::new(left + 7., middle),
        Point2D::new(left + 31., middle),
    ]
}

fn menu(rect: Rect) -> Rect {
    Rect::xywh(
        rect.origin.x + rect.size.x - MENU_WIDTH,
        (rect.origin.y - MENU_HEIGHT - 6.).max(0.),
        MENU_WIDTH,
        MENU_HEIGHT,
    )
}

fn row(panel: Rect, index: usize) -> Rect {
    let offset = if index >= 3 { 6. } else { 0. };
    Rect::xywh(
        panel.origin.x + 4.,
        panel.origin.y + 4. + ROW_HEIGHT * index as f32 + offset,
        MENU_WIDTH - 8.,
        ROW_HEIGHT,
    )
}

impl ConnectionControls {
    pub(super) fn for_editor(state: &EditorState) -> Option<Self> {
        let ui = &state.editor_ui;
        if ui.workspace.visible
            || !crate::widgets::host_canvas_geometry::motion_timeline_available(state)
        {
            return None;
        }
        Some(Self {
            visibility: ui.connection_visibility(),
            open: ui.prototype.menu_open,
            scale_labels: ui.scale_flow_labels,
            labels: [
                "flow.jumps",
                "flow.notes",
                "flow.scaleLabels",
                "flow.showAll",
                "flow.hideAll",
            ]
            .map(|key| translate(ui, key)),
        })
    }

    pub(super) fn hit(&self, rect: Rect, point: Point2D) -> Option<Button> {
        if rect.size.x < FULL_WIDTH {
            return None;
        }
        if self.open && menu(rect).contains(point) {
            return ACTIONS.into_iter().enumerate().find_map(|(index, action)| {
                row(menu(rect), index).contains(point).then_some(action)
            });
        }
        if !rect.contains(point) {
            return None;
        }
        centers(rect)
            .into_iter()
            .zip([Button::Connections, Button::ConnectionMenu])
            .find_map(|(center, action)| zoom_hit(center.x, center.y, point).then_some(action))
    }

    pub(super) fn paint(&self, bar: &StatusBar, cx: &mut PaintCx<'_>, rect: Rect) {
        if rect.size.x < FULL_WIDTH {
            return;
        }
        let theme = &bar.theme;
        let arrow = if self.open {
            Icon::ChevronDown
        } else {
            Icon::ChevronUp
        };
        for (center, (button, icon, size, active)) in centers(rect).into_iter().zip([
            (
                Button::Connections,
                Icon::Link,
                15.,
                self.visibility != ConnectionVisibility::NONE,
            ),
            (Button::ConnectionMenu, arrow, 12., self.open),
        ]) {
            let color = paint_control_bg(
                cx,
                theme,
                center.x - ICON_SIZE / 2.,
                center.y,
                button,
                bar.hover,
                bar.pressed,
            );
            draw_icon(
                cx.backend,
                icon,
                Point2D::new(center.x - size / 2., center.y - size / 2.),
                size,
                if active { theme.primary } else { color },
                1.6,
            );
        }
        if !self.open {
            return;
        }
        let panel = menu(rect);
        paint_kit_surface(
            cx.backend,
            theme,
            panel,
            9.,
            Some(theme.popover),
            Some((theme.border, 1.)),
        );
        cx.backend.fill_rect(
            Rect::xywh(
                panel.origin.x + 8.,
                panel.origin.y + 3. * ROW_HEIGHT + 6.,
                MENU_WIDTH - 16.,
                1.,
            ),
            theme.border,
        );
        for (index, action) in ACTIONS.into_iter().enumerate() {
            let item = row(panel, index);
            if bar.hover == Some(action) {
                cx.backend.fill_round_rect(item, 5., theme.button_hover);
            }
            let left = item.origin.x;
            let middle = item.origin.y + ROW_HEIGHT / 2.;
            if index < 2 {
                let ink = if index == 0 {
                    theme.primary
                } else {
                    crate::widgets::canvas_prototype_connections::NOTE
                };
                cx.backend
                    .fill_oval(Rect::xywh(left + 10., middle - 4., 8., 8.), ink);
            }
            let checked = match action {
                Button::ShowJumps => self.visibility.jumps,
                Button::ShowNotes => self.visibility.notes,
                Button::ScaleFlowLabels => self.scale_labels,
                _ => false,
            };
            if checked {
                draw_icon(
                    cx.backend,
                    Icon::Check,
                    Point2D::new(left + item.size.x - 22., middle - 7.),
                    14.,
                    theme.foreground,
                    1.8,
                );
            }
            let label = TextLayout::single_run(
                self.labels[index],
                "system-ui",
                12.,
                theme.foreground.to_jian(),
                Point2D::new(0., 0.),
            );
            cx.backend
                .draw_text(&label, Point2D::new(left + 26., middle + 4.5));
        }
    }
}

impl StatusBar {
    pub(crate) fn connection_hint(
        &self,
        rect: Rect,
        point: Point2D,
    ) -> Option<(Point2D, &'static str)> {
        let controls = self.connections.as_ref()?;
        if controls.open {
            return None;
        }
        let [toggle, menu] = centers(rect);
        match controls.hit(rect, point)? {
            Button::Connections => Some((
                toggle,
                if controls.visibility == ConnectionVisibility::NONE {
                    "flow.showAll"
                } else {
                    "flow.hideAll"
                },
            )),
            Button::ConnectionMenu => Some((menu, "flow.visibility")),
            _ => None,
        }
    }

    pub fn paint_connection_hint(
        &self,
        cx: &mut PaintCx<'_>,
        state: &EditorState,
        rect: Rect,
        now_ms: u64,
    ) {
        let Some(hover) = state.editor_ui.prototype.hover else {
            return;
        };
        let point = Point2D::new(hover.center.0, hover.center.1);
        if self.hover.is_some() && self.connection_hint(rect, point) == Some((point, hover.label)) {
            crate::widgets::canvas_prototype_connections::tooltip::paint(
                cx,
                state,
                Rect::xywh(
                    0.,
                    0.,
                    rect.origin.x + rect.size.x,
                    rect.origin.y + rect.size.y,
                ),
                Some(hover),
                now_ms,
            );
        }
    }

    pub fn contains(&self, rect: Rect, point: Point2D) -> bool {
        rect.contains(point)
            || self.connections.as_ref().is_some_and(|control| {
                rect.size.x >= FULL_WIDTH && control.open && menu(rect).contains(point)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::floating_panel_hover_flow::press_status_bar;
    use crate::widgets::host_canvas_geometry::status_bar_rect;

    #[test]
    fn narrow_canvas_keeps_zoom_and_timeline_without_overlapping_controls() {
        let state = EditorState::new();
        let bar = StatusBar::for_editor(&state);
        let width = fitted_width(&state, 180.);
        assert_eq!(width, STATUS_BAR_WIDTH + TIMELINE_SECTION_W);
        let rect = Rect::xywh(0., 150., width, STATUS_BAR_HEIGHT);
        let (_, _, plus) = bar.glyph_x(rect);
        assert_eq!(
            bar.control_at(rect, Point2D::new(plus + 7., 166.)),
            Some(Button::ZoomIn)
        );
        assert_eq!(
            bar.control_at(rect, Point2D::new(StatusBar::timeline_x(rect) + 7., 166.)),
            Some(Button::Timeline)
        );
        assert!(bar.connection_hint(rect, centers(rect)[0]).is_none());
    }

    #[test]
    fn prototype_connections_filter_without_selection_and_dismiss() {
        let mut state = EditorState::new();
        let rect = status_bar_rect(&state, 1280., 720.).unwrap();
        let [toggle, arrow] = centers(rect);
        let click = |state: &mut EditorState, point| {
            assert!(press_status_bar(state, rect, point).is_some());
            state.editor_ui.pressed_button = None;
        };
        assert!(state.selection.is_empty());
        assert_eq!(
            StatusBar::for_editor(&state)
                .connection_hint(rect, toggle)
                .unwrap()
                .1,
            "flow.showAll"
        );
        click(&mut state, toggle);
        assert_eq!(
            state.editor_ui.connection_visibility(),
            ConnectionVisibility::ALL
        );
        click(&mut state, arrow);
        assert!(state.editor_ui.prototype.menu_open);
        let item = |index| row(menu(rect), index).origin + Point2D::new(12., 12.);
        click(&mut state, item(0));
        assert_eq!(
            state.editor_ui.connection_visibility(),
            ConnectionVisibility {
                jumps: false,
                notes: true
            }
        );
        click(&mut state, item(1));
        assert_eq!(
            state.editor_ui.connection_visibility(),
            ConnectionVisibility::NONE
        );
        click(&mut state, item(2));
        assert!(state.editor_ui.scale_flow_labels);
        assert!(state.editor_ui.prototype.menu_open);
        assert!(!state.editor_ui.prototype_connections_visible());
        click(&mut state, item(3));
        assert_eq!(
            state.editor_ui.connection_visibility(),
            ConnectionVisibility::ALL
        );
        assert!(!state.editor_ui.prototype.menu_open);
        click(&mut state, arrow);
        assert!(state.editor_ui.scale_flow_labels);
        click(&mut state, item(2));
        assert!(!state.editor_ui.scale_flow_labels);
        click(&mut state, item(4));
        assert!(!state.editor_ui.prototype_connections_visible());
        click(&mut state, arrow);
        click(&mut state, Point2D::new(20., 20.));
        assert!(!state.editor_ui.prototype.menu_open);
        click(&mut state, arrow);
        assert!(crate::widgets::canvas_prototype_connections::cancel(
            &mut state
        ));
        assert!(!state.editor_ui.prototype.menu_open);
        assert!(!state.undo());
    }
}

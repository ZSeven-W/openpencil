use super::super::*;
use super::support::state_with_three_vars;

fn wide_variables() -> EditorState {
    let mut state = state_with_three_vars();
    let values = (1..=8).map(|index| format!("Mode {index}")).collect();
    state
        .doc
        .themes
        .get_or_insert_with(Default::default)
        .insert("mode".into(), values);
    state.editor_ui.variables_current_axis = Some("mode".into());
    state.editor_ui.variables_panel_open = true;
    state
}

fn panel_rect() -> Rect {
    Rect {
        origin: Point2D::new(80.0, 60.0),
        size: Point2D::new(VARIABLES_PANEL_WIDTH, VARIABLES_PANEL_DEFAULT_HEIGHT),
    }
}

#[test]
fn overflow_reserves_space_for_a_scrollbar_below_the_rows() {
    let panel = VariablesPanel::for_editor(&wide_variables());
    let mut rect = panel_rect();
    let narrow = panel.rows_viewport(rect);
    rect.size.x = 1600.0;
    assert!(narrow.size.y < panel.rows_viewport(rect).size.y);
}

#[test]
fn theme_picker_stays_fixed_when_switching_to_the_last_scrolled_variant() {
    use crate::widgets::variables_panel_flow::apply_hit;

    let mut state = wide_variables();
    state
        .ui
        .variables
        .active_theme
        .insert("mode".into(), "Mode 1".into());
    let rect = panel_rect();
    let panel = VariablesPanel::for_editor(&state);
    let chip = panel.chip_rect(rect);
    let columns = panel.columns(rect);
    assert!(columns.max > 0.0);
    assert!(chip.origin.x + chip.size.x <= columns.viewport.origin.x);
    state.editor_ui.variables_scroll_x = columns.max;
    let scrolled = VariablesPanel::for_editor(&state);
    assert_eq!(scrolled.chip_rect(rect), chip);
    let point = Point2D::new(chip.origin.x + 10.0, chip.origin.y + 12.0);
    apply_hit(&mut state, scrolled.hit_test(rect, point).unwrap(), 0);
    let open = VariablesPanel::for_editor(&state);
    let (_, _, menu) = open.axis_dropdown(rect).unwrap();
    let last = Point2D::new(point.x, menu.origin.y + 7.5 * DROPDOWN_ROW_HEIGHT);
    apply_hit(&mut state, open.hit_test(rect, last).unwrap(), 1);
    assert_eq!(state.ui.variables.active_theme["mode"], "Mode 8");
    assert_eq!(state.editor_ui.variables_scroll_x, columns.max);
    let selected = VariablesPanel::for_editor(&state);
    assert_eq!(selected.chip_rect(rect), chip);
    let header = Point2D::new(
        columns.viewport.origin.x + columns.viewport.size.x - 12.0,
        point.y,
    );
    assert_eq!(
        selected.hit_test(rect, header),
        Some(VariablesPanelHit::ToggleVariantMenu("Mode 8".into()))
    );
}

#[test]
fn scrolled_header_swatch_and_menu_target_the_same_last_variant() {
    let mut state = wide_variables();
    state.editor_ui.variables_scroll_x = 10000.0;
    let mut rect = panel_rect();
    for width in [240.0, 480.0, 700.0, 820.0, 1600.0] {
        rect.size.x = width;
        let panel = VariablesPanel::for_editor(&state);
        assert!(panel.chip_rect(rect).origin.x >= rect.origin.x + PAD_X);
        let columns = panel.columns(rect);
        let last = columns.origin() + 7.0 * columns.width;
        let header_y = rect.origin.y + HEADER_HEIGHT + 16.0;
        let row_y = panel.rows_viewport(rect).origin.y + 18.0;
        if width >= VARIABLES_PANEL_MIN_WIDTH {
            assert_eq!(
                panel.hit_test(rect, Point2D::new(last + 8.0, row_y)),
                Some(VariablesPanelHit::ColorSwatch { row: 0, variant: 7 })
            );
        }
        assert_eq!(
            panel.hit_test(
                rect,
                Point2D::new(last.max(value_column_x(rect)) + 8.0, header_y)
            ),
            Some(VariablesPanelHit::ToggleVariantMenu("Mode 8".into()))
        );
        assert_eq!(
            panel.hit_test(rect, Point2D::new(rect.origin.x + 60.0, row_y)),
            Some(VariablesPanelHit::NameCell(0))
        );
        assert_eq!(
            panel.hit_test(rect, Point2D::new(rect.origin.x + width - 30.0, header_y)),
            Some(VariablesPanelHit::AddVariant)
        );
        let menu = panel.variant_menu_rect(rect, "Mode 8");
        assert!(menu.origin.x + menu.size.x <= rect.origin.x + width);
        state.editor_ui.variables_variant_menu_value = Some("Mode 8".into());
        let opened = VariablesPanel::for_editor(&state);
        assert_eq!(
            opened.hit_test(
                rect,
                Point2D::new(menu.origin.x + 16.0, menu.origin.y + 45.0)
            ),
            Some(VariablesPanelHit::VariantMenuDelete("Mode 8".into()))
        );
        state.editor_ui.variables_variant_menu_value = None;
    }
}

#[test]
fn track_click_and_drag_keep_the_grab_point_and_clamp_both_ends() {
    let mut state = wide_variables();
    let rect = panel_rect();
    let panel = VariablesPanel::for_editor(&state);
    let columns = panel.columns(rect);
    let track = columns.track();
    let right = track.origin.x + track.size.x;
    assert_eq!(
        panel.hit_test(rect, Point2D::new(right - 1.0, track.origin.y + 6.0)),
        Some(VariablesPanelHit::ColumnScrollbar)
    );
    columns.start_drag(&mut state, right - 1.0);
    assert_eq!(state.editor_ui.variables_scroll_x, columns.max);
    let grab = state.editor_ui.variables_column_drag.unwrap();
    columns.drag(&mut state, track.origin.x + track.size.x / 2.0, grab);
    assert!((state.editor_ui.variables_scroll_x - columns.max / 2.0).abs() < 0.01);
    columns.drag(&mut state, track.origin.x - 20.0, grab);
    assert_eq!(state.editor_ui.variables_scroll_x, 0.0);
}

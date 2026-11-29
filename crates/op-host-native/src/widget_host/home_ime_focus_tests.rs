//! Host-level tests for the Home composer's software-keyboard contract:
//! the IME focus follows the input box on touch hosts (the shell lowers
//! the keyboard off the ABI bool flip), the desktop keeps its
//! always-focused reading, and the keyboard band never covers the
//! composer.

use super::WidgetHostNative;
use op_editor_core::size_class::EditorSizeClass;
use op_editor_ui::widgets::{HomeLayout, HomeSurface};
use op_editor_ui::Point2D;

const W: f32 = 390.0;
const H: f32 = 844.0;
/// A representative iPhone software-keyboard band.
const KEYBOARD_H: f32 = 336.0;
const WIDE_W: f32 = 1440.0;
const WIDE_H: f32 = 900.0;
/// A shorter phone viewport whose compact composer sits INSIDE the
/// keyboard band (at full height 844 the input box clears 336 pt without
/// scrolling, so the reveal has nothing to do there).
const COVERED_H: f32 = 640.0;

#[test]
fn home_prompt_click_and_ime_use_the_real_painted_multiline_geometry() {
    for (compact, width, height) in [(false, WIDE_W, WIDE_H), (true, W, H), (true, 320.0, H)] {
        let mut host = if compact {
            touch_compact_home()
        } else {
            desktop_home()
        };
        host.now_ms = 2_000;
        let home = &mut host.editor_state_mut().editor_ui.home;
        home.shown_at_ms = 1;
        home.composer_focused = false;
        home.set_draft("Wi宽🙂第一行\n第二行\n结尾");
        let original_caret = home.input.caret();
        let input = home_layout(&host, width, height).input_box;
        let mut frame = jian_render::PainterSceneAdapter::new(width as u32, height as u32, 1.0);
        let w_advance =
            op_editor_ui::RenderBackend::measure_text_family(&mut frame, "W", 14.0, "Inter");
        host.paint(&mut frame, width, height);
        assert!(host.home_input_geometry.is_some());
        if compact {
            assert!(!host.editor_state().editor_ui.home.composer_focused);
            assert!(!host.text_input_focus_active());
        }
        let text_top = input.origin.y + if compact { 11.0 } else { 13.0 };
        let text_x = input.origin.x + if compact { 11.0 } else { 14.0 };
        assert!(host.apply_press(text_x + w_advance + 0.1, text_top + 3.0, width, height));
        if compact {
            assert_eq!(
                host.editor_state().editor_ui.home.input.caret(),
                original_caret,
                "touch down waits for release to distinguish a tap from a scroll"
            );
            assert!(!host.editor_state().editor_ui.home.composer_focused);
        }
        host.apply_release_with_viewport(width, height);
        assert_eq!(host.editor_state().editor_ui.home.input.caret(), 1);
        assert!(host.apply_input_paste("新增"));
        assert_eq!(
            host.editor_state().editor_ui.home.draft,
            "W新增i宽🙂第一行\n第二行\n结尾"
        );
        let end = host.editor_state().editor_ui.home.input.text().len();
        host.editor_state_mut().editor_ui.home.set_caret(end, 2_000);
        host.paint(&mut frame, width, height);
        let anchor = host.ime_anchor_rect(width, height).unwrap();
        let focused_input = home_layout(&host, width, height).input_box;
        let focused_text_top = focused_input.origin.y + if compact { 11.0 } else { 13.0 };
        assert!((anchor.origin.y - (focused_text_top + 2.0 * 18.9)).abs() < 0.01);
    }
}

#[test]
fn dragging_from_a_home_prompt_scrolls_without_moving_the_caret_or_raising_the_keyboard() {
    let mut host = touch_compact_home();
    host.editor_state_mut()
        .editor_ui
        .home
        .set_draft("第一行\n第二行\n第三行");
    let caret = host.editor_state().editor_ui.home.input.caret();
    let input = home_layout(&host, W, H).input_box;
    let point = Point2D::new(input.origin.x + 14.0, input.origin.y + 13.0);
    assert!(host.apply_press(point.x, point.y, W, H));
    assert!(host.apply_cursor_move(point.x, point.y - 48.0));
    host.apply_release_with_viewport(W, H);
    assert_eq!(host.editor_state().editor_ui.home.input.caret(), caret);
    assert!(!host.editor_state().editor_ui.home.composer_focused);
    assert!(!host.text_input_focus_active());
    assert!(host.editor_state().editor_ui.home.scroll_y > 0.0);
}

#[test]
fn home_modal_keyboard_routes_selection_clipboard_and_ime_to_settings() {
    use op_editor_core::agent_settings::{BuiltinAgentField, SettingsFocus};

    for touch in [false, true] {
        let mut host = if touch {
            touch_compact_home()
        } else {
            desktop_home()
        };
        {
            let home = &mut host.editor_state_mut().editor_ui.home;
            home.set_draft("keep this brief");
            home.composer_focused = true;
        }
        assert!(host.apply_toggle_agent_settings());
        {
            let ui = &mut host.editor_state_mut().editor_ui;
            assert!(!ui.home.composer_focused);
            ui.agent_settings.begin_builtin_agent_draft();
            ui.agent_settings.focus =
                Some(SettingsFocus::BuiltinAgentDraft(BuiltinAgentField::Model));
            ui.settings_input.set_text("glm-5.2");
            // A stale picker below settings must not steal Backspace either.
            ui.chat_model_picker.open = true;
            ui.chat_model_picker_input.set_text("keep picker search");
        }
        assert!(
            host.text_input_focus_active(),
            "the settings field raises the touch keyboard"
        );
        assert!(host.apply_select_all());
        assert_eq!(host.input_copy_text().as_deref(), Some("glm-5.2"));
        assert!(host.apply_input_paste("glm-5.3-flash\r\nsecond-model"));
        assert_eq!(
            host.editor_state().editor_ui.settings_input.text(),
            "glm-5.3-flash\nsecond-model"
        );

        assert!(host.apply_select_all());
        assert!(host.apply_backspace());
        assert_eq!(host.editor_state().editor_ui.settings_input.text(), "");
        assert!(host.apply_input_paste("old-model"));
        assert!(host.apply_select_all());
        host.apply_ime_preedit("glm", Some((0, 3)));
        assert!(host
            .editor_state()
            .editor_ui
            .home
            .input
            .composition()
            .is_none());
        assert!(host.apply_ime_commit("glm-5.3-flash"));
        assert_eq!(
            host.editor_state().editor_ui.settings_input.text(),
            "glm-5.3-flash"
        );
        assert!(host.apply_select_all());
        assert_eq!(host.input_cut_text().as_deref(), Some("glm-5.3-flash"));
        let ui = &host.editor_state().editor_ui;
        assert_eq!(ui.settings_input.text(), "");
        assert_eq!(ui.home.draft, "keep this brief");
        assert_eq!(ui.home.input.highlight_range(), None);
        assert_eq!(ui.chat_model_picker_input.text(), "keep picker search");
    }
}

/// A compact phone host with the Home takeover up (touch chrome on).
fn touch_compact_home() -> WidgetHostNative {
    let mut state = op_editor_core::EditorState::starter();
    state.editor_ui.touch = true;
    state.editor_ui.size_class = EditorSizeClass::Compact;
    state.editor_ui.home.visible = true;
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    host
}

/// A desktop host with Home up — no touch chrome, no software keyboard.
fn desktop_home() -> WidgetHostNative {
    let mut state = op_editor_core::EditorState::starter();
    state.editor_ui.home.visible = true;
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    host
}

fn center(rect: op_editor_ui::Rect) -> Point2D {
    Point2D::new(
        rect.origin.x + rect.size.x / 2.0,
        rect.origin.y + rect.size.y / 2.0,
    )
}

fn home_layout(host: &WidgetHostNative, w: f32, h: f32) -> HomeLayout {
    HomeSurface::for_editor(host.editor_state())
        .expect("home visible")
        .layout(w, h)
}

/// A compact tap defers to release and replays through the ordinary
/// press ladder; drive the pair and return whether the replay ran.
fn tap(host: &mut WidgetHostNative, x: f32, y: f32) -> bool {
    tap_in(host, x, y, W, H)
}

fn tap_in(host: &mut WidgetHostNative, x: f32, y: f32, w: f32, h: f32) -> bool {
    host.apply_press(x, y, w, h) && host.apply_release_with_viewport(w, h)
}

#[test]
fn touch_home_keyboard_focus_follows_the_input_box() {
    let mut host = touch_compact_home();
    assert!(
        !host.text_input_focus_active(),
        "an untouched Home must not claim the software keyboard"
    );

    let input = center(home_layout(&host, W, H).input_box);
    assert!(tap(&mut host, input.x, input.y), "the deferred tap replays");
    assert!(
        host.text_input_focus_active(),
        "the input box owns the keyboard"
    );

    // The task grid releases it again.
    let tab = center(home_layout(&host, W, H).tabs[0]);
    assert!(tap(&mut host, tab.x, tab.y));
    assert!(
        !host.text_input_focus_active(),
        "a task-grid tap must release the keyboard"
    );

    // So does a tap on the hero copy (no Home target there).
    let hero = center(home_layout(&host, W, H).welcome);
    assert!(host.apply_press(hero.x, hero.y, W, H));
    host.apply_release_with_viewport(W, H);
    assert!(
        !host.text_input_focus_active(),
        "a hero tap must release the keyboard"
    );
}

#[test]
fn desktop_home_keeps_the_keyboard_claimed() {
    let mut host = desktop_home();
    assert!(
        host.text_input_focus_active(),
        "desktop Home IS the composer: focused before any press"
    );

    let input = center(home_layout(&host, WIDE_W, WIDE_H).input_box);
    assert!(host.apply_press(input.x, input.y, WIDE_W, WIDE_H));
    assert!(host.text_input_focus_active());

    let tab = center(home_layout(&host, WIDE_W, WIDE_H).tabs[0]);
    assert!(host.apply_press(tab.x, tab.y, WIDE_W, WIDE_H));
    assert!(
        !host.editor_state().editor_ui.home.composer_focused,
        "the press still updates the composer's own bit"
    );
    assert!(
        host.text_input_focus_active(),
        "desktop focus must not regress: there is no soft keyboard to dismiss"
    );
}

#[test]
fn keyboard_occlusion_scrolls_the_composer_clear_of_the_band() {
    let mut host = touch_compact_home();
    let input = center(home_layout(&host, W, H).input_box);
    assert!(tap_in(&mut host, input.x, input.y, W, H));
    assert!(host.text_input_focus_active());

    assert!(host.set_keyboard_occlusion(KEYBOARD_H));
    let layout = home_layout(&host, W, H);
    let visible_bottom = H - KEYBOARD_H;
    // The whole composer clears, not just the box being typed in: a
    // visible caret with 开始设计 still buried is a dead end on a phone.
    // The focused composer folds the page and lifts (mobile spec), so it can
    // clear the band without scrolling at all — the contract is the clearance.
    let composer_bottom = layout.send.origin.y + layout.send.size.y;
    assert!(
        composer_bottom + 0.01 <= visible_bottom,
        "the composer's send button must clear the keyboard band:          {composer_bottom} > {visible_bottom}"
    );

    // Zero occlusion no longer forces any scroll.
    let before = host.editor_state().editor_ui.home.scroll_y;
    assert!(host.set_keyboard_occlusion(0.0));
    assert_eq!(
        host.editor_state().editor_ui.home.scroll_y,
        before,
        "no keyboard, no forced scroll"
    );
}

#[test]
fn a_page_too_short_for_the_whole_composer_still_clears_the_input_box() {
    // 640 pt minus a 336 pt keyboard cannot hold the whole composer, and
    // the reveal is clamped by the page's own max scroll. The floor it
    // must still deliver: the box the caret is in.
    let mut host = touch_compact_home();
    let input = center(home_layout(&host, W, COVERED_H).input_box);
    assert!(tap_in(&mut host, input.x, input.y, W, COVERED_H));
    assert!(host.set_keyboard_occlusion(KEYBOARD_H));

    let layout = home_layout(&host, W, COVERED_H);
    let input_bottom = layout.input_box.origin.y + layout.input_box.size.y;
    let visible_bottom = COVERED_H - KEYBOARD_H;
    assert!(
        input_bottom + 0.01 <= visible_bottom,
        "the input box must clear the keyboard band: {input_bottom} > {visible_bottom}"
    );
}

#[test]
fn focusing_after_the_keyboard_raised_scrolls_the_composer_into_view() {
    // Keyboard first, focus second: the Sheet press itself must do the
    // reveal or the just-tapped composer stays buried.
    let mut host = touch_compact_home();
    assert!(host.set_keyboard_occlusion(KEYBOARD_H));

    let input = center(home_layout(&host, W, H).input_box);
    assert!(tap_in(&mut host, input.x, input.y, W, H));
    assert!(host.text_input_focus_active());

    let layout = home_layout(&host, W, H);
    let visible_bottom = H - KEYBOARD_H;
    let composer_bottom = layout.send.origin.y + layout.send.size.y;
    assert!(
        composer_bottom + 0.01 <= visible_bottom,
        "the just-focused composer must be revealed: {composer_bottom} > {visible_bottom}"
    );
}

#[test]
fn an_already_visible_composer_is_left_where_the_reader_put_it() {
    // The reveal is one-way: it pulls a covered box up, it never pulls an
    // already-visible page back down to recover slack (the agent-settings
    // reveal leaves an in-view field alone for the same reason).
    let mut host = touch_compact_home();
    let max_scroll = op_editor_ui::widgets::home_surface::max_scroll_for_mode(
        W,
        COVERED_H,
        host.editor_state().editor_ui.home.task,
        op_editor_ui::widgets::home_surface::model_chip_width(""),
        true,
        host.editor_state().editor_ui.locale,
    );
    assert!(max_scroll > 0.0, "precondition: the compact page scrolls");
    let parked = max_scroll / 2.0;
    host.editor_state_mut().editor_ui.home.scroll_y = parked;

    let input = center(home_layout(&host, W, COVERED_H).input_box);
    assert!(tap_in(&mut host, input.x, input.y, W, COVERED_H));
    assert!(host.text_input_focus_active());
    assert_eq!(
        host.editor_state().editor_ui.home.scroll_y,
        parked,
        "the tap alone must not move the page"
    );

    // A band far too short to reach the composer at this scroll.
    assert!(host.set_keyboard_occlusion(8.0));
    let layout = home_layout(&host, W, COVERED_H);
    let input_bottom = layout.input_box.origin.y + layout.input_box.size.y;
    assert!(
        input_bottom < COVERED_H - 8.0,
        "precondition: the composer already clears the band"
    );
    assert_eq!(
        host.editor_state().editor_ui.home.scroll_y,
        parked,
        "a visible composer must not move the page"
    );
}

#[test]
fn home_vertical_arrows_move_select_and_respect_ime_and_modal_ownership() {
    let mut host = desktop_home();
    host.last_viewport_w = WIDE_W;
    host.last_viewport_h = WIDE_H;
    host.editor_state_mut()
        .editor_ui
        .home
        .set_draft("abcd\nefgh\nijkl");
    host.editor_state_mut().editor_ui.home.set_caret(12, 0);
    assert!(host.apply_home_vertical_caret(false, false));
    assert_eq!(host.editor_state().editor_ui.home.input.caret(), 7);
    assert!(host.apply_home_vertical_caret(false, true));
    assert_eq!(
        host.editor_state().editor_ui.home.input.highlight_range(),
        Some((2, 7))
    );
    host.editor_state_mut()
        .editor_ui
        .home
        .input
        .set_composition("ni", 2, 0);
    let caret = host.editor_state().editor_ui.home.input.caret();
    assert!(host.apply_home_vertical_caret(true, false));
    assert_eq!(host.editor_state().editor_ui.home.input.caret(), caret);
    host.editor_state_mut().editor_ui.agent_settings_open = true;
    assert!(!host.apply_home_vertical_caret(true, false));
}

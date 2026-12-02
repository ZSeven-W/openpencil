use super::*;

/// Every char is 10 px wide; the font box is 16 + 4.
fn fixed(style: &BrowserTextStyle<'_>) -> BrowserMetrics {
    BrowserMetrics {
        width: style.text.chars().count() as f32 * 10.0,
        ascent: 16.0,
        descent: 4.0,
        ink_ascent: 14.0,
        ink_descent: 3.0,
    }
}

fn run(text: &str) -> StyledRun<'_> {
    StyledRun {
        text,
        font_family: Some("Inter"),
        font_size: 20.0,
        font_weight: 400,
        font_style: FontStyleKind::Normal,
        letter_spacing: 0.0,
    }
}

fn measure_layout(
    runs: &[StyledRun<'_>],
    max_width: Option<f32>,
    line_height: f32,
) -> MeasureResult {
    browser_layout(
        &MeasureRequest {
            runs,
            line_height,
            max_width,
        },
        fixed,
    )
}

#[test]
fn break_units_keep_trailing_space_and_isolate_newlines() {
    assert_eq!(break_units("ab cd  ef"), vec!["ab ", "cd  ", "ef"]);
    assert_eq!(break_units("ab\ncd"), vec!["ab", "\n", "cd"]);
    assert_eq!(break_units("نمستے"), vec!["نمستے"]);
}

#[test]
fn natural_width_is_the_whole_line_and_never_zero_for_visible_text() {
    let r = measure_layout(&[run("नमस्ते दुनिया")], None, 0.0);
    assert_eq!(r.line_count, 1);
    assert_eq!(r.width, 130.0);
    assert_eq!(r.height, 20.0);
    assert_eq!(r.baseline, 16.0);
}

#[test]
fn a_budget_wraps_at_whitespace_and_drops_the_wrapped_space() {
    // "aaaa " (50) + "bbbb" (40) = 90 > 60, so "bbbb" wraps.
    let r = measure_layout(&[run("aaaa bbbb")], Some(60.0), 0.0);
    assert_eq!(r.line_count, 2);
    assert_eq!(r.width, 40.0);
    assert_eq!(r.height, 40.0);
}

#[test]
fn an_overlong_word_overflows_instead_of_looping() {
    let r = measure_layout(&[run("aaaaaaaaaa")], Some(30.0), 0.0);
    assert_eq!(r.line_count, 1);
    assert_eq!(r.width, 100.0);
}

#[test]
fn newlines_and_authored_line_height_use_the_paint_line_box() {
    let r = measure_layout(&[run("ab\ncd")], None, 0.0);
    assert_eq!(r.line_count, 2);
    assert_eq!(r.height, 2.0 * 20.0 * DEFAULT_PAINT_LINE_HEIGHT);
    let r = measure_layout(&[run("ab")], None, 1.5);
    assert_eq!(r.height, 30.0);
}

#[test]
fn runs_accumulate_on_one_line_with_letter_spacing() {
    let mut spaced = run("cd");
    spaced.letter_spacing = 2.0;
    let r = measure_layout(&[run("ab"), spaced], None, 0.0);
    assert_eq!(r.width, 44.0);
}

#[test]
fn no_runs_measure_empty() {
    let r = measure_layout(&[], None, 0.0);
    assert_eq!((r.width, r.height, r.line_count), (0.0, 0.0, 0));
}

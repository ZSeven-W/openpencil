use super::*;

fn style<'a>(text: &'a str, family: &'a str) -> BrowserTextStyle<'a> {
    BrowserTextStyle {
        text,
        family,
        font_size: 16.0,
        weight: 400,
        italic: false,
    }
}

#[test]
fn css_font_keeps_authored_stack_first_and_quotes_named_families() {
    let css = css_font_shorthand(&style("x", "Inter, 'Noto Sans SC', sans-serif"));
    assert!(
        css.starts_with("400 16px \"Inter\", \"Noto Sans SC\", sans-serif, system-ui"),
        "{css}"
    );
    assert!(css.contains("\"Noto Color Emoji\""), "{css}");
}

#[test]
fn css_font_marks_italic_and_survives_empty_family_and_bad_size() {
    let mut s = style("x", "");
    s.italic = true;
    s.weight = 700;
    s.font_size = f32::NAN;
    let css = css_font_shorthand(&s);
    assert!(css.starts_with("italic 700 14px system-ui"), "{css}");
}

#[test]
fn css_font_escapes_quotes_in_family_names() {
    let css = css_font_shorthand(&style("x", "Bad\"Name"));
    assert!(css.contains("\"Bad\\\"Name\""), "{css}");
}

#[test]
fn first_baseline_centres_the_font_box_in_the_authored_line_box() {
    let m = BrowserMetrics {
        width: 10.0,
        ascent: 16.0,
        descent: 4.0,
        ink_ascent: 12.0,
        ink_descent: 3.0,
    };
    assert_eq!(first_baseline(&m, 20.0, 0.0), 16.0);
    // 30px box, 20px font box -> 5px half-leading above the ascent.
    assert_eq!(first_baseline(&m, 20.0, 1.5), 21.0);
}

#[test]
fn align_offset_uses_the_container_width_only_when_known() {
    assert_eq!(align_offset(TextAlign::Center, 40.0, 100.0), 30.0);
    assert_eq!(align_offset(TextAlign::End, 40.0, 100.0), 60.0);
    assert_eq!(align_offset(TextAlign::Start, 40.0, 100.0), 0.0);
    assert_eq!(align_offset(TextAlign::End, 40.0, 0.0), 0.0);
}

#[test]
fn tile_columns_cover_the_width_exactly_without_exceeding_the_cap() {
    assert_eq!(tile_columns(10, 1024), vec![(0, 10)]);
    assert_eq!(
        tile_columns(2500, 1024),
        vec![(0, 1024), (1024, 1024), (2048, 452)]
    );
    assert!(tile_columns(0, 1024).is_empty());
}

#[test]
fn measure_is_cached_and_deterministic_without_a_canvas() {
    let mut text = BrowserText::new();
    let a = text.measure(&style("ab中", "Inter"));
    let b = text.measure(&style("ab中", "Inter"));
    assert_eq!(a, b);
    assert!(a.width > 0.0);
}

#[test]
fn layout_run_without_a_canvas_paints_nothing_instead_of_panicking() {
    let mut text = BrowserText::new();
    let run = TextRun {
        content: "مرحبا".into(),
        font_family: "Inter".into(),
        font_size: 16.0,
        font_weight: 400,
        color: jian_core::scene::Color::rgba(0, 0, 0, 255),
        origin: jian_core::geometry::Point::new(0.0, 0.0),
        max_width: 0.0,
        align: TextAlign::Start,
        line_height: 0.0,
    };
    assert!(text
        .sprites_for_layout_run(&run, false, [0.0, 0.0], true, 2.0)
        .is_empty());
}

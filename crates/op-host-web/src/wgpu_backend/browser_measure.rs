//! Layout text measurement that agrees with the browser text fallback.
//!
//! Flex layout sizes text leaves through `op-pen-loader`'s measure seam,
//! which defaults to `jian-text`. Runs the registered fonts cannot cover
//! shape to nothing there, so layout gave them zero width — the node's box
//! collapsed, its selection outline vanished and clicks missed it — while
//! [`super::browser_text`] painted them at full width. This backend takes the
//! same branch as paint: covered runs stay on `jian-text`, uncovered ones are
//! measured by the browser and line-broken greedily at whitespace.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use jian_core::layout::measure::{
    FontStyleKind, MeasureBackend, MeasureRequest, MeasureResult, StyledRun,
};
use op_pen_loader::{JianTextMeasure, MeasureBackendFactory, MeasureBackendKind};

use super::browser_text::{first_baseline, BrowserMetrics, BrowserText, BrowserTextStyle};

/// `jian-text`'s multi-line paint line height when none is authored.
const DEFAULT_PAINT_LINE_HEIGHT: f32 = 1.2;

/// Install the browser-aware backend as the process-wide layout measurer.
pub fn install_browser_aware_layout_measure() {
    op_pen_loader::replace_measure_backend_factory(Arc::new(BrowserAwareMeasureFactory));
}

struct BrowserAwareMeasureFactory;

impl MeasureBackendFactory for BrowserAwareMeasureFactory {
    fn kind(&self) -> MeasureBackendKind {
        MeasureBackendKind::JianText
    }

    fn create_backend(&self) -> Rc<dyn MeasureBackend> {
        Rc::new(BrowserAwareMeasure {
            inner: JianTextMeasure::new(),
            browser: RefCell::new(BrowserText::new()),
        })
    }

    fn font_generation(&self) -> u64 {
        jian_text::font_generation()
    }
}

struct BrowserAwareMeasure {
    inner: JianTextMeasure,
    browser: RefCell<BrowserText>,
}

impl MeasureBackend for BrowserAwareMeasure {
    fn measure(&self, req: &MeasureRequest<'_>) -> MeasureResult {
        let covered = req.runs.iter().all(|run| {
            self.inner
                .with_font_system_mut(|fs| fs.covers_text(run.text))
        });
        if covered {
            return self.inner.measure(req);
        }
        let mut browser = self.browser.borrow_mut();
        browser_layout(req, |style| browser.measure(style))
    }

    fn font_generation(&self) -> u64 {
        self.inner.font_generation()
    }
}

fn style_of<'a>(run: &StyledRun<'_>, text: &'a str, family: &'a str) -> BrowserTextStyle<'a> {
    BrowserTextStyle {
        text,
        family,
        font_size: run.font_size,
        weight: run.font_weight,
        italic: matches!(run.font_style, FontStyleKind::Italic),
    }
}

/// Split `text` into break units: each word keeps its trailing whitespace,
/// and every `\n` is its own unit (a hard break).
fn break_units(text: &str) -> Vec<&str> {
    let mut units = Vec::new();
    let mut start = 0;
    let mut in_space = false;
    for (i, ch) in text.char_indices() {
        if ch == '\n' {
            if start < i {
                units.push(&text[start..i]);
            }
            units.push(&text[i..i + 1]);
            start = i + 1;
            in_space = false;
        } else if ch.is_whitespace() {
            in_space = true;
        } else if in_space {
            units.push(&text[start..i]);
            start = i;
            in_space = false;
        }
    }
    if start < text.len() {
        units.push(&text[start..]);
    }
    units
}

/// Greedy line layout of `req` with `measure` supplying browser metrics.
pub(super) fn browser_layout(
    req: &MeasureRequest<'_>,
    mut measure: impl FnMut(&BrowserTextStyle<'_>) -> BrowserMetrics,
) -> MeasureResult {
    if req.runs.is_empty() {
        return MeasureResult {
            width: 0.0,
            height: 0.0,
            line_count: 0,
            baseline: 0.0,
        };
    }
    let budget = req.max_width.filter(|w| w.is_finite() && *w > 0.0);
    let mut lines: Vec<f32> = vec![0.0];
    // Width of the current line's trailing whitespace, dropped if it wraps.
    let mut trailing_space = 0.0_f32;
    let mut font_box: Option<BrowserMetrics> = None;
    let mut max_size = 0.0_f32;
    let mut has_newline = false;

    for run in req.runs {
        let family = run.font_family.unwrap_or("");
        if run.font_size.is_finite() {
            max_size = max_size.max(run.font_size);
        }
        // Font box from the run itself so an empty run still sets metrics.
        let probe = measure(&style_of(
            run,
            if run.text.is_empty() { " " } else { run.text },
            family,
        ));
        font_box = Some(match font_box {
            Some(b) if b.font_height() >= probe.font_height() => b,
            _ => probe,
        });
        for unit in break_units(run.text) {
            if unit == "\n" {
                has_newline = true;
                lines.push(0.0);
                trailing_space = 0.0;
                continue;
            }
            let spacing = run.letter_spacing * unit.chars().count() as f32;
            let width = measure(&style_of(run, unit, family)).width + spacing;
            let word = unit.trim_end();
            let word_width = if word.len() == unit.len() {
                width
            } else {
                measure(&style_of(run, word, family)).width
                    + run.letter_spacing * word.chars().count() as f32
            };
            let current = lines.last_mut().expect("at least one line");
            if let Some(limit) = budget {
                if *current > 0.0 && *current - trailing_space + word_width > limit {
                    *current -= trailing_space;
                    lines.push(0.0);
                }
            }
            let current = lines.last_mut().expect("at least one line");
            *current += width;
            trailing_space = width - word_width;
        }
    }
    if let Some(last) = lines.last_mut() {
        *last -= trailing_space;
    }

    let font_box = font_box.expect("non-empty runs");
    let line_count = lines.len().clamp(1, usize::from(u16::MAX)) as u16;
    let width = lines.iter().fold(0.0_f32, |w, l| w.max(*l)).max(0.0);
    let authored = req.line_height.is_finite() && req.line_height > 0.0;
    let height = if authored || has_newline {
        let mult = if authored {
            req.line_height
        } else {
            DEFAULT_PAINT_LINE_HEIGHT
        };
        f32::from(line_count) * max_size * mult
    } else {
        f32::from(line_count) * font_box.font_height()
    };
    MeasureResult {
        width,
        height: height.max(0.0),
        line_count,
        baseline: first_baseline(&font_box, max_size, req.line_height),
    }
}

#[cfg(test)]
#[path = "browser_measure_tests.rs"]
mod tests;

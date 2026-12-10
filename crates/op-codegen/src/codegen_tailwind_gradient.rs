//! Gradient fills → Tailwind background utilities for the
//! `react-tailwind` target.
//!
//! `.op` linear-gradient angles follow CSS exactly (0° = bottom→top,
//! 90° = left→right, 180° = top→bottom, 270° = right→left), so the CSS
//! angle *is* the `.op` angle: no offset is applied.

use jian_ops_schema::style::GradientStop;

use super::style::{color_class, css_color, Classes};
use super::Ctx;
use crate::fmt_num;

/// Linear-gradient background classes. Axis-aligned gradients whose
/// stops fit `from`/`via`/`to` use `bg-gradient-to-{t,r,b,l}`; any other
/// angle or stop list becomes `bg-[linear-gradient(<angle>deg,...)]`.
pub(super) fn linear(ctx: &mut Ctx, angle: f32, stops: &[GradientStop]) -> Classes {
    let mut classes = Classes::default();
    // Normalised to [0, 360) in hundredths of a degree.
    let hundredths = (f64::from(angle) * 100.0).round().rem_euclid(36_000.0);
    let direction = match hundredths as u32 {
        0 => Some("t"),
        9_000 => Some("r"),
        18_000 => Some("b"),
        27_000 => Some("l"),
        _ => None,
    };
    if let Some(direction) = direction {
        if let Some(stop_classes) = stop_utilities(ctx, stops) {
            classes.push(format!("bg-gradient-to-{direction}"));
            for class in stop_classes {
                classes.push(class);
            }
            return classes;
        }
    }
    classes.push(format!(
        "bg-[linear-gradient({}deg,{})]",
        fmt_num(hundredths / 100.0),
        stop_list(ctx, stops)
    ));
    classes
}

/// `color_offset%` stops joined for an arbitrary `*-gradient(...)` value.
pub(super) fn stop_list(ctx: &mut Ctx, stops: &[GradientStop]) -> String {
    stops
        .iter()
        .filter_map(|stop| {
            let color = css_color(ctx, &stop.color)?;
            Some(format!("{color}_{}%", percent(stop.offset)))
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// `from-*` [`via-*`] `to-*` colour-stop utilities, with a position
/// utility only where a stop sits off Tailwind's default (0% / 50% /
/// 100%). `None` when the stops do not fit: more than three, or a colour
/// with no utility form.
fn stop_utilities(ctx: &mut Ctx, stops: &[GradientStop]) -> Option<Vec<String>> {
    let roles: &[(&str, &str)] = match stops.len() {
        2 => &[("from", "0"), ("to", "100")],
        3 => &[("from", "0"), ("via", "50"), ("to", "100")],
        _ => return None,
    };
    let mut out = Vec::with_capacity(stops.len() * 2);
    for (stop, &(prefix, default_pos)) in stops.iter().zip(roles) {
        out.push(color_class(ctx, prefix, &stop.color, None)?);
        let pos = percent(stop.offset);
        if pos != default_pos {
            out.push(format!("{prefix}-[{pos}%]"));
        }
    }
    Some(out)
}

/// A 0..1 stop offset as a percentage rounded to one decimal.
fn percent(offset: f32) -> String {
    fmt_num((f64::from(offset) * 1000.0).round() / 10.0)
}

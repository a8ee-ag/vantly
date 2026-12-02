//! Line geometry for the small history charts: the newest point sits at the
//! right edge, gaps (no value yet) split the line.

/// The chart's coordinate box: x in `0..=capacity-1`, y in `0..=HEIGHT`.
pub const HEIGHT: f64 = 100.0;

/// SVG `points` strings, one per unbroken run of values.
pub fn polylines(values: &[Option<f64>], capacity: usize, max: f64) -> Vec<String> {
    let max = if max > 0.0 { max } else { 1.0 };
    let offset = capacity.saturating_sub(values.len());
    let mut lines = Vec::new();
    let mut current: Vec<String> = Vec::new();
    for (index, value) in values.iter().enumerate() {
        match value {
            Some(value) => {
                let y = HEIGHT - (value / max).clamp(0.0, 1.0) * HEIGHT;
                current.push(format!("{},{:.1}", offset + index, y));
            }
            None => flush(&mut current, &mut lines),
        }
    }
    flush(&mut current, &mut lines);
    lines
}

/// A lone point cannot be drawn as a line: it is widened to a short dash.
fn flush(current: &mut Vec<String>, lines: &mut Vec<String>) {
    match current.len() {
        0 => {}
        1 => {
            let point = current.pop().unwrap_or_default();
            lines.push(format!("{point} {point}"));
        }
        _ => lines.push(std::mem::take(current).join(" ")),
    }
}

/// Upper bound for auto-scaled charts (traffic): the peak, at least `floor`.
pub fn auto_max(series: &[&[Option<f64>]], floor: f64) -> f64 {
    series
        .iter()
        .flat_map(|values| values.iter().flatten())
        .fold(floor, |max, value| max.max(*value))
}

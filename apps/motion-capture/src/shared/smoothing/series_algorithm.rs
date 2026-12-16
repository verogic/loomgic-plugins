/// The values with each gap filled in a straight line between its neighbours (the nearest value at
/// either end).
///
/// # Parameters
///
/// - `values`: the series, `None` where nothing is known.
///
/// # Returns
///
/// One value per place; 100 everywhere when nothing at all is known.
pub fn fill_gaps(values: &[Option<f64>]) -> Vec<f64> {
    let known: Vec<(usize, f64)> = values
        .iter()
        .enumerate()
        .filter_map(|(at, value)| value.map(|v| (at, v)))
        .collect();
    if known.is_empty() {
        return vec![100.0; values.len()];
    }
    (0..values.len())
        .map(|at| match known.binary_search_by(|(k, _)| k.cmp(&at)) {
            Ok(found) => known[found].1,
            Err(0) => known[0].1,
            Err(after) if after == known.len() => known[after - 1].1,
            Err(after) => {
                let (a, va) = known[after - 1];
                let (b, vb) = known[after];
                va + (vb - va) * (at - a) as f64 / (b - a) as f64
            }
        })
        .collect()
}

/// `reduce` of the values within `radius` places of each place (fewer at the ends).
///
/// # Parameters
///
/// - `values`: the series.
/// - `radius`: how many places either side to take.
/// - `reduce`: what to make of each stretch, for example its largest value or its mean.
///
/// # Returns
///
/// One value per place.
pub fn window(values: &[f64], radius: usize, reduce: impl Fn(&[f64]) -> f64) -> Vec<f64> {
    (0..values.len())
        .map(|at| {
            let from = at.saturating_sub(radius);
            let to = (at + radius + 1).min(values.len());
            reduce(&values[from..to])
        })
        .collect()
}

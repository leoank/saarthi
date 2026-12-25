//! What tokens cost at list prices, for the hub's numbers and a client's alike.

/// Dollars per million tokens: input, output, cache read, cache write. By family, since
/// model ids carry dates; kept here until the hub carries a table of its own (ADR-0030).
fn price(model: &str) -> Option<[f64; 4]> {
    let m = model.to_ascii_lowercase();
    if m.contains("haiku") {
        Some([1.0, 5.0, 0.1, 1.25])
    } else if m.contains("sonnet") {
        Some([3.0, 15.0, 0.3, 3.75])
    } else if m.contains("opus") || m.contains("fable") || m.contains("mythos") {
        Some([15.0, 75.0, 1.5, 18.75])
    } else {
        None
    }
}

/// An estimate in dollars of a model's tokens, in the same order; 0 for an unknown model.
pub fn cost(model: &str, tokens: [u64; 4]) -> f64 {
    price(model).map_or(0.0, |p| tokens.iter().zip(p).map(|(n, p)| *n as f64 * p).sum::<f64>() / 1e6)
}

//! What tokens cost at list prices, for the hub's numbers and a client's alike, by
//! <https://platform.claude.com/docs/en/about-claude/pricing> as it was read on [`READ`].
//!
//! Left out, as the page prices them apart and the record does not say them: fast mode (twice the price), US-only
//! inference (1.1 times), batches (half) and web searches (a cent each).

/// The day the prices were read. The hub's page and the guide say it too, which a test of the hub's and `checks.prices` hold them to.
pub const READ: &str = "25 December 2026";

/// Tokens of a kind each: input, output, read from the cache, written to it, and how many of those written are kept
/// for an hour and not for five minutes.
pub type Tokens = [u64; 5];

/// A prompt of more tokens than this is a long one, dearer with some models.
pub const LONG: u64 = 100_000;

/// Dollars per million tokens: input, output, cache read, cache write for five minutes, and for an hour.
type Price = [f64; 5];

/// A family and version, its prices, and those of a long prompt where they differ.
type Row = (&'static str, (u32, u32), Price, Option<Price>);

/// The newest of a family first.
const PRICES: &[Row] = &[
    ("fable", (5, 2), [8.0, 40.0, 0.2, 10.0, 16.0], None),
    ("fable", (5, 1), [10.0, 50.0, 0.25, 12.5, 20.0], None),
    ("fable", (5, 0), [10.0, 50.0, 1.0, 12.5, 20.0], None),
    ("mythos", (5, 2), [8.0, 40.0, 0.2, 10.0, 16.0], None),
    ("mythos", (5, 1), [10.0, 50.0, 0.25, 12.5, 20.0], None),
    ("mythos", (5, 0), [10.0, 50.0, 1.0, 12.5, 20.0], None),
    ("opus", (5, 6), [4.0, 20.0, 0.2, 5.0, 8.0], None),
    ("opus", (5, 5), [4.0, 20.0, 0.2, 5.0, 8.0], None),
    ("opus", (5, 0), [5.0, 25.0, 0.5, 6.25, 10.0], None),
    ("opus", (4, 8), [5.0, 25.0, 0.5, 6.25, 10.0], None),
    ("opus", (4, 7), [5.0, 25.0, 0.5, 6.25, 10.0], None),
    ("opus", (4, 6), [5.0, 25.0, 0.5, 6.25, 10.0], None),
    ("opus", (4, 5), [5.0, 25.0, 0.5, 6.25, 10.0], None),
    ("opus", (4, 1), [15.0, 75.0, 1.5, 18.75, 30.0], None),
    ("opus", (4, 0), [15.0, 75.0, 1.5, 18.75, 30.0], None),
    ("sonnet", (5, 6), [2.0, 10.0, 0.1, 2.5, 4.0], None),
    ("sonnet", (5, 5), [2.0, 10.0, 0.1, 2.5, 4.0], None),
    ("sonnet", (5, 0), [2.0, 10.0, 0.2, 2.5, 4.0], None),
    ("sonnet", (4, 6), [3.0, 15.0, 0.3, 3.75, 6.0], None),
    ("sonnet", (4, 5), [3.0, 15.0, 0.3, 3.75, 6.0], None),
    ("sonnet", (4, 0), [3.0, 15.0, 0.3, 3.75, 6.0], None),
    ("haiku", (5, 5), [0.1, 0.5, 0.01, 0.125, 0.2], Some([0.5, 2.5, 0.05, 0.625, 1.0])),
    ("haiku", (4, 5), [1.0, 5.0, 0.1, 1.25, 2.0], None),
];

/// The prices of a model by its id, which may carry a date, a cloud's prefix or a context's size:
/// `us.anthropic.claude-opus-4-5-20251101-v1:0`, `claude-sonnet-5-5[1m]`. A version that is not in the table has the
/// price of the one before it, so a newer one the newest; one older than all, or another family's, has none.
fn price(model: &str, long: bool) -> Option<Price> {
    let id = model.to_ascii_lowercase();
    let parts: Vec<&str> = id.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let at = parts.iter().position(|p| PRICES.iter().any(|(family, ..)| family == p))?;
    // A date is a number too, of eight digits.
    let number = |p: &&str| p.parse::<u32>().ok().filter(|_| p.len() < 6);
    let after: Vec<u32> = parts[at + 1..].iter().map_while(number).collect();
    // `claude-3-5-sonnet` has it before its name; an alias, `opus`, has none and means the newest.
    let version = if after.is_empty() { parts[..at].iter().filter_map(number).collect() } else { after };
    let version = version.first().map_or((u32::MAX, 0), |major| (*major, version.get(1).copied().unwrap_or(0)));
    let (.., price, dearer) = PRICES.iter().find(|(family, known, ..)| *family == parts[at] && *known <= version)?;
    Some(dearer.filter(|_| long).unwrap_or(*price))
}

/// Whether a message's prompt was a long one, all that was read for it counted.
pub fn long([input, _, read, written, _]: Tokens) -> bool {
    input + read + written > LONG
}

/// An estimate in dollars of what tokens of a model's cost: a message's, or of several together if their prompts were
/// all `long` ones or none was. 0 for a model without a price.
pub fn cost(model: &str, tokens: Tokens, long: bool) -> f64 {
    let [input, output, read, written, hour] = tokens;
    let hour = hour.min(written);
    let each = [input, output, read, written - hour, hour];
    price(model, long).map_or(0.0, |p| each.iter().zip(p).map(|(n, p)| *n as f64 * p).sum::<f64>() / 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The page's table row by row, in its order: input, 5 minutes, an hour, cache read, output.
    #[test]
    fn every_model_of_the_page_has_its_prices() {
        for (id, long, [input, five, hour, read, output]) in [
            ("claude-fable-5-2", false, [8.0, 10.0, 16.0, 0.20, 40.0]),
            ("claude-mythos-5-2", false, [8.0, 10.0, 16.0, 0.20, 40.0]),
            ("claude-fable-5-1", false, [10.0, 12.50, 20.0, 0.25, 50.0]),
            ("claude-mythos-5-1", false, [10.0, 12.50, 20.0, 0.25, 50.0]),
            ("claude-fable-5", false, [10.0, 12.50, 20.0, 1.0, 50.0]),
            ("claude-mythos-5", false, [10.0, 12.50, 20.0, 1.0, 50.0]),
            ("claude-opus-5-6", false, [4.0, 5.0, 8.0, 0.20, 20.0]),
            ("claude-opus-5-5", false, [4.0, 5.0, 8.0, 0.20, 20.0]),
            ("claude-opus-5", false, [5.0, 6.25, 10.0, 0.50, 25.0]),
            ("claude-opus-4-8", false, [5.0, 6.25, 10.0, 0.50, 25.0]),
            ("claude-opus-4-7", false, [5.0, 6.25, 10.0, 0.50, 25.0]),
            ("claude-opus-4-6", false, [5.0, 6.25, 10.0, 0.50, 25.0]),
            ("claude-opus-4-5", false, [5.0, 6.25, 10.0, 0.50, 25.0]),
            ("claude-opus-4-1", false, [15.0, 18.75, 30.0, 1.50, 75.0]),
            ("claude-opus-4", false, [15.0, 18.75, 30.0, 1.50, 75.0]),
            ("claude-sonnet-5-6", false, [2.0, 2.50, 4.0, 0.10, 10.0]),
            ("claude-sonnet-5-5", false, [2.0, 2.50, 4.0, 0.10, 10.0]),
            ("claude-sonnet-5", false, [2.0, 2.50, 4.0, 0.20, 10.0]),
            ("claude-sonnet-4-6", false, [3.0, 3.75, 6.0, 0.30, 15.0]),
            ("claude-sonnet-4-5", false, [3.0, 3.75, 6.0, 0.30, 15.0]),
            ("claude-sonnet-4", false, [3.0, 3.75, 6.0, 0.30, 15.0]),
            ("claude-haiku-5-5", false, [0.10, 0.125, 0.20, 0.01, 0.50]),
            ("claude-haiku-5-5", true, [0.50, 0.625, 1.0, 0.05, 2.50]),
            ("claude-haiku-4-5", false, [1.0, 1.25, 2.0, 0.10, 5.0]),
        ] {
            assert_eq!(price(id, long), Some([input, output, read, five, hour]), "{id}, long: {long}");
        }
        assert_eq!(PRICES.len(), 23);
        assert!(PRICES.windows(2).all(|w| w[0].0 != w[1].0 || w[0].1 > w[1].1), "the newest of a family first");
        assert_eq!(price("claude-opus-5-6", true), price("claude-opus-5-6", false), "a long prompt is no dearer");
    }

    #[test]
    fn an_id_is_understood_with_what_else_is_in_it() {
        let same =
            |id: &str, as_: &str| assert!(price(id, false) == price(as_, false) && price(id, false).is_some(), "{id}");
        same("claude-haiku-4-5-20251001", "claude-haiku-4-5");
        same("claude-opus-4-20250514", "claude-opus-4");
        same("claude-opus-4-1-20250805", "claude-opus-4-1");
        same("claude-sonnet-4-5[1m]", "claude-sonnet-4-5");
        same("claude-sonnet-4[1m]", "claude-sonnet-4");
        same("Claude-Opus-5-6", "claude-opus-5-6");
        same("us.anthropic.claude-opus-4-1-20250805-v1:0", "claude-opus-4-1");
        same("claude-opus-4-1@20250805", "claude-opus-4-1");
        // An alias is the newest, and so is a version the table does not have yet.
        same("opus", "claude-opus-5-6");
        same("sonnet[1m]", "claude-sonnet-5-6");
        same("claude-opus-5-7", "claude-opus-5-6");
        same("claude-opus-7", "claude-opus-5-6");
        same("claude-haiku-6-20270101", "claude-haiku-5-5");
        // One between two that it has costs what the one before it did.
        same("claude-opus-4-9", "claude-opus-4-8");
        for none in
            ["claude-3-5-sonnet-20241022", "claude-3-opus-20240229", "claude-haiku-3", "gpt-5", "", "<synthetic>"]
        {
            assert_eq!(price(none, false), None, "{none}");
        }
    }

    #[test]
    fn a_message_costs_by_what_was_written_for_how_long_and_by_its_prompt() {
        let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-12, "{got} is not {want}");
        let message = |model, tokens| cost(model, tokens, long(tokens));
        near(message("claude-opus-5-6", [1000, 500, 80_000, 3000, 0]), 0.004 + 0.01 + 0.016 + 0.015);
        near(message("claude-opus-5-6", [1000, 500, 80_000, 3000, 2000]), 0.004 + 0.01 + 0.016 + 0.005 + 0.016);
        // The prompt is all that was read, from the cache and into it.
        near(message("claude-haiku-5-5", [1000, 100, 90_000, 9000, 0]), 0.0001 + 0.00005 + 0.0009 + 0.001125);
        near(message("claude-haiku-5-5", [1001, 0, 90_000, 9000, 0]), 0.0005005 + 0.0045 + 0.005625);
        near(message("gpt-5", [1000, 500, 0, 0, 0]), 0.0);
    }
}

//! What a request costs: a small price table and one function.
//!
//! Only the models whose price the vendor publishes are in the table; any other model shows
//! tokens only. A local provider costs nothing. The table is plain data so the settings can
//! override a price. There is no cap: the cost is shown, never used to block a request.

use crate::message::Usage;
use serde::{Deserialize, Serialize};

/// When the built-in prices were read from the vendor's pricing page.
pub const PRICES_AS_OF: &str = "2026-12-03";

/// The price of one model, in US dollars per million tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelPrice {
    /// The model id (a dated snapshot of it, `<id>-<date>`, has the same price).
    pub model: String,
    /// Input tokens.
    pub input: f64,
    /// Input tokens read from the cache.
    pub cache_read: f64,
    /// Input tokens written to the cache.
    pub cache_write: f64,
    /// Output tokens.
    pub output: f64,
    /// The date the price was read, `YYYY-MM-DD`.
    pub as_of: String,
}

/// The prices known to the program.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PriceTable {
    /// One entry per model; a later entry for the same model wins (an override).
    pub prices: Vec<ModelPrice>,
}

impl Default for PriceTable {
    fn default() -> Self {
        Self::builtin()
    }
}

impl PriceTable {
    /// The four current Claude models. Input and output are the published prices; the cache
    /// columns use the vendor's published multipliers (a read costs a tenth of the input price,
    /// a five-minute write 1.25 times). To recheck when prices change; override in Settings.
    pub fn builtin() -> Self {
        let row = |model: &str, input: f64, output: f64| ModelPrice {
            model: model.to_owned(),
            input,
            cache_read: input * 0.1,
            cache_write: input * 1.25,
            output,
            as_of: PRICES_AS_OF.to_owned(),
        };
        Self {
            prices: vec![
                row("claude-opus-5-5", 4.0, 20.0),
                row("claude-sonnet-5-5", 2.0, 10.0),
                row("claude-haiku-5-5", 0.10, 0.50),
                row("claude-fable-5-2", 8.0, 40.0),
            ],
        }
    }

    /// An empty table (every model shows tokens only).
    pub fn empty() -> Self {
        Self { prices: Vec::new() }
    }

    /// Sets the price of a model, replacing an earlier one.
    pub fn set(&mut self, price: ModelPrice) {
        self.prices.retain(|p| p.model != price.model);
        self.prices.push(price);
    }

    /// The price of `model`: an exact id, or a dated snapshot of a known id.
    pub fn get(&self, model: &str) -> Option<&ModelPrice> {
        let exact = self.prices.iter().rev().find(|p| p.model == model);
        exact.or_else(|| {
            self.prices.iter().rev().find(|p| {
                model
                    .strip_prefix(p.model.as_str())
                    .is_some_and(|rest| rest.starts_with('-') && rest.len() > 1)
            })
        })
    }

    /// The cost of `usage` in dollars: `Some(0.0)` for a local provider, `None` for a model
    /// without a price (the caller shows tokens only).
    pub fn cost(&self, model: &str, usage: &Usage, local: bool) -> Option<f64> {
        if local {
            return Some(0.0);
        }
        let p = self.get(model)?;
        let per = |tokens: u64, price: f64| tokens as f64 * price / 1_000_000.0;
        Some(
            per(usage.input_tokens, p.input)
                + per(usage.cache_read_tokens, p.cache_read)
                + per(usage.cache_write_tokens, p.cache_write)
                + per(usage.output_tokens, p.output),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn opus_costs_four_and_twenty_per_million() {
        let u = Usage {
            input_tokens: 1_000_000,
            output_tokens: 500_000,
            ..Usage::default()
        };
        let c = PriceTable::builtin()
            .cost("claude-opus-5-5", &u, false)
            .unwrap();
        assert!(near(c, 4.0 + 10.0), "{c}");
    }

    #[test]
    fn the_cache_columns_count() {
        let u = Usage {
            cache_read_tokens: 1_000_000,
            cache_write_tokens: 1_000_000,
            ..Usage::default()
        };
        let c = PriceTable::builtin()
            .cost("claude-sonnet-5-5", &u, false)
            .unwrap();
        assert!(near(c, 0.2 + 2.5), "{c}");
    }

    #[test]
    fn an_unknown_model_shows_tokens_only() {
        let u = Usage::default();
        assert_eq!(PriceTable::builtin().cost("gpt-x", &u, false), None);
        assert_eq!(PriceTable::builtin().cost("claude-opus-5", &u, false), None);
    }

    #[test]
    fn a_local_provider_costs_nothing_whatever_the_model() {
        let u = Usage {
            input_tokens: 9_000_000,
            ..Usage::default()
        };
        assert_eq!(PriceTable::builtin().cost("whatever", &u, true), Some(0.0));
    }

    #[test]
    fn a_dated_snapshot_has_the_price_of_its_model() {
        let t = PriceTable::builtin();
        assert!(t.get("claude-opus-5-5-20261201").is_some());
        assert!(t.get("claude-opus-5-5x").is_none());
        assert!(t.get("claude-opus-5-5-").is_none());
    }

    #[test]
    fn an_override_wins() {
        let mut t = PriceTable::builtin();
        t.set(ModelPrice {
            model: "claude-opus-5-5".into(),
            input: 1.0,
            cache_read: 0.1,
            cache_write: 1.25,
            output: 2.0,
            as_of: "2027-01-01".into(),
        });
        let u = Usage {
            input_tokens: 1_000_000,
            ..Usage::default()
        };
        assert!(near(t.cost("claude-opus-5-5", &u, false).unwrap(), 1.0));
    }
}

//! Claude token usage and its estimated cost, overall and by label, with an optional
//! cost limit that pauses play once it's reached.
//!
//! Totals are kept in memory. Whoever owns the tracker can save `snapshot()` and
//! start the next run from it with `UsageTracker::resume`.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use threatflux_anthropic_sdk::models::Usage;
use tracing::warn;

/// USD per million input and output tokens. Not fetched live; keep in sync with
/// Anthropic's published pricing.
fn price_per_million_tokens(model: &str) -> Option<(f64, f64)> {
    match model {
        "claude-haiku-5-5" => Some((0.10, 0.50)),
        "claude-haiku-4-5" => Some((1.00, 5.00)),
        "claude-sonnet-5-5" | "claude-sonnet-5" => Some((2.00, 10.00)),
        "claude-sonnet-4-6" => Some((3.00, 15.00)),
        "claude-opus-5-5" => Some((4.00, 20.00)),
        "claude-opus-5" | "claude-opus-4-8" | "claude-opus-4-7" | "claude-opus-4-6" => Some((5.00, 25.00)),
        "claude-fable-5-1" | "claude-fable-5" => Some((10.00, 50.00)),
        _ => None,
    }
}

/// What a 5-minute cache write costs relative to normal input, on every model.
const CACHE_WRITE_MULTIPLIER: f64 = 1.25;

/// USD per million tokens read from the prompt cache. Usually a tenth of the input
/// price, but the newest models are set separately.
fn cache_read_price(model: &str, input_price: f64) -> f64 {
    match model {
        "claude-opus-5-5" => 0.20,
        "claude-sonnet-5-5" => 0.10,
        "claude-fable-5-1" => 0.25,
        _ => input_price * 0.1,
    }
}

fn per_million(tokens: u32, price: f64) -> f64 {
    (f64::from(tokens) / 1_000_000.0) * price
}

/// Estimated USD cost of one completion, or `None` for a model with no known price.
fn estimate_cost_usd(model: &str, usage: &Usage) -> Option<f64> {
    let (input_price, output_price) = price_per_million_tokens(model)?;
    Some(
        per_million(usage.input_tokens, input_price)
            + per_million(usage.output_tokens, output_price)
            + per_million(usage.cache_read_input_tokens, cache_read_price(model, input_price))
            + per_million(usage.cache_creation_input_tokens, input_price * CACHE_WRITE_MULTIPLIER),
    )
}

/// Estimated USD cost of one Messages API response, from its `model` and `usage`.
/// Zero for a model with no known price, or a response without usage.
pub fn response_cost_usd(response: &serde_json::Value) -> f64 {
    let Some(model) = response["model"].as_str() else { return 0.0 };
    let Ok(usage) = serde_json::from_value::<Usage>(response["usage"].clone()) else { return 0.0 };
    estimate_cost_usd(model, &usage).unwrap_or(0.0)
}

/// What caching changed about one completion's cost: reads save money and writes
/// cost a little extra, so this can be negative.
fn cache_savings_usd(model: &str, usage: &Usage) -> Option<f64> {
    let (input_price, _) = price_per_million_tokens(model)?;
    Some(
        per_million(usage.cache_read_input_tokens, input_price - cache_read_price(model, input_price))
            - per_million(usage.cache_creation_input_tokens, input_price * (CACHE_WRITE_MULTIPLIER - 1.0)),
    )
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageTotals {
    /// Input tokens that weren't cached. Cached ones are counted separately below.
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub request_count: u64,
    /// Leaves out the token cost of `unpriced_requests`, rather than counting them free.
    pub estimated_cost_usd: f64,
    /// Requests on a model with no known price.
    pub unpriced_requests: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    /// Net saving from caching: see `cache_savings_usd`.
    pub cache_saved_usd: f64,
}

impl UsageTotals {
    fn add(&mut self, model: &str, usage: &Usage) {
        self.input_tokens += u64::from(usage.input_tokens);
        self.output_tokens += u64::from(usage.output_tokens);
        self.request_count += 1;
        self.cache_read_tokens += u64::from(usage.cache_read_input_tokens);
        self.cache_write_tokens += u64::from(usage.cache_creation_input_tokens);
        self.cache_saved_usd += cache_savings_usd(model, usage).unwrap_or(0.0);
        match estimate_cost_usd(model, usage) {
            Some(cost) => self.estimated_cost_usd += cost,
            None => self.unpriced_requests += 1,
        }
    }
}

/// Totals at a moment: overall, and by label.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UsageSnapshot {
    pub overall: UsageTotals,
    pub by_label: HashMap<String, UsageTotals>,
}

#[derive(Debug, Default)]
pub struct UsageTracker {
    cost_limit_usd: Option<f64>,
    inner: Mutex<UsageSnapshot>,
    failures_in_a_row: Mutex<u32>,
}

impl UsageTracker {
    pub fn new(cost_limit_usd: Option<f64>) -> Self {
        Self::resume(UsageSnapshot::default(), cost_limit_usd)
    }

    /// Carries on from totals saved earlier.
    pub fn resume(snapshot: UsageSnapshot, cost_limit_usd: Option<f64>) -> Self {
        Self { cost_limit_usd, inner: Mutex::new(snapshot), failures_in_a_row: Mutex::new(0) }
    }

    pub fn record(&self, label: &str, model: &str, usage: &Usage) {
        *self.failures_in_a_row.lock().expect("failures mutex poisoned") = 0;
        let mut inner = self.inner.lock().expect("usage mutex poisoned");
        inner.overall.add(model, usage);
        inner.by_label.entry(label.to_string()).or_default().add(model, usage);
        if price_per_million_tokens(model).is_none() {
            warn!(model, "no price for this model, so its cost isn't counted");
        }
    }

    /// Notes a failed call. Returns how many have failed in a row.
    pub fn record_failure(&self, error: &str) -> u32 {
        let mut failures = self.failures_in_a_row.lock().expect("failures mutex poisoned");
        *failures += 1;
        warn!(error, in_a_row = *failures, "a Claude call failed");
        *failures
    }

    /// The estimated spend so far, in dollars.
    pub fn cost_usd(&self) -> f64 {
        self.inner.lock().expect("usage mutex poisoned").overall.estimated_cost_usd
    }

    /// Whether spend has reached the cost limit. Always false without one.
    pub fn over_cost_limit(&self) -> bool {
        self.cost_limit_usd.is_some_and(|limit| self.inner.lock().expect("usage mutex poisoned").overall.estimated_cost_usd >= limit)
    }

    pub fn snapshot(&self) -> UsageSnapshot {
        self.inner.lock().expect("usage mutex poisoned").clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(input_tokens: u32, output_tokens: u32) -> Usage {
        Usage {
            input_tokens,
            output_tokens,
            cache_creation_input_tokens: 0,
            cache_read_input_tokens: 0,
            cache_creation: None,
            server_tool_use: None,
            inference_geo: None,
            service_tier: None,
        }
    }

    #[test]
    fn prices_cache_reads_and_writes_and_tracks_the_saving() {
        let tracker = UsageTracker::new(None);
        let mut cached = usage(1_000_000, 0);
        cached.cache_read_input_tokens = 1_000_000;
        cached.cache_creation_input_tokens = 1_000_000;
        tracker.record("dm", "claude-opus-5-5", &cached);

        let overall = tracker.snapshot().overall;
        // $4 input + $0.20 read + $5 write.
        assert!((overall.estimated_cost_usd - 9.20).abs() < 1e-9, "{}", overall.estimated_cost_usd);
        // $3.80 saved on the read, less the $1 write premium.
        assert!((overall.cache_saved_usd - 2.80).abs() < 1e-9, "{}", overall.cache_saved_usd);
    }

    #[test]
    fn totals_by_label_and_leaves_unknown_models_unpriced() {
        let tracker = UsageTracker::new(None);
        tracker.record("dm", "claude-opus-5-5", &usage(100, 20));
        tracker.record("dm", "claude-opus-5-5", &usage(50, 10));
        tracker.record("other", "claude-mystery", &usage(200, 40));
        let snapshot = tracker.snapshot();
        assert_eq!((snapshot.overall.input_tokens, snapshot.overall.request_count, snapshot.overall.unpriced_requests), (350, 3, 1));
        assert_eq!(snapshot.by_label["dm"].output_tokens, 30);
        assert_eq!(snapshot.by_label["other"].estimated_cost_usd, 0.0);
    }

    #[test]
    fn stops_at_the_cost_limit_and_resumes_from_saved_totals() {
        let tracker = UsageTracker::new(Some(1.0));
        assert!(!tracker.over_cost_limit());
        tracker.record("dm", "claude-opus-5-5", &usage(0, 50_000));
        assert!(tracker.over_cost_limit(), "50k output tokens on Opus 5.5 is $1");
        assert!(!UsageTracker::new(None).over_cost_limit());

        let resumed = UsageTracker::resume(tracker.snapshot(), Some(2.0));
        assert!(!resumed.over_cost_limit());
        assert_eq!(resumed.snapshot().overall.output_tokens, 50_000);
    }
}

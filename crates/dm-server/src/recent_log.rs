//! The server's latest warnings and errors, kept in memory for the admin API, so
//! they can be read without a shell on the server. A `tracing` layer copies each
//! one as it's logged; the oldest go once there are `KEEP`.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::Mutex;

use serde::Serialize;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::Context;

/// How many lines are kept.
const KEEP: usize = 500;

static LINES: Mutex<VecDeque<Line>> = Mutex::new(VecDeque::new());

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    /// When, in ms since the epoch.
    pub at: i64,
    /// "warn" or "error".
    pub level: &'static str,
    /// The module that logged it.
    pub target: String,
    /// Its message, then its fields as `name=value`.
    pub message: String,
}

/// Keeps warnings and errors as they're logged. Add it to the subscriber in `main`.
pub struct RecentLog;

impl<S: Subscriber> tracing_subscriber::Layer<S> for RecentLog {
    fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
        let level = match *event.metadata().level() {
            Level::ERROR => "error",
            Level::WARN => "warn",
            _ => return,
        };
        let mut text = Text::default();
        event.record(&mut text);
        let message = if text.fields.is_empty() { text.message } else { format!("{} {}", text.message, text.fields.trim_start()) };
        keep(Line { at: crate::db::now_ms(), level, target: event.metadata().target().to_string(), message });
    }
}

fn keep(line: Line) {
    let mut lines = LINES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if lines.len() >= KEEP {
        lines.pop_front();
    }
    lines.push_back(line);
}

/// The latest lines, newest first: errors only if `errors_only`, at most `limit`,
/// and none older than `since` (ms since the epoch) if given.
pub fn lines(errors_only: bool, since: Option<i64>, limit: usize) -> Vec<Line> {
    let lines = LINES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    lines
        .iter()
        .rev()
        .filter(|line| !errors_only || line.level == "error")
        .filter(|line| since.is_none_or(|since| line.at >= since))
        .take(limit)
        .cloned()
        .collect()
}

/// How many warnings and errors there have been since `since`.
pub fn counts(since: i64) -> (usize, usize) {
    let lines = LINES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let recent = lines.iter().filter(|line| line.at >= since);
    recent.fold((0, 0), |(warnings, errors), line| if line.level == "error" { (warnings, errors + 1) } else { (warnings + 1, errors) })
}

#[derive(Default)]
struct Text {
    message: String,
    fields: String,
}

impl Visit for Text {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        } else {
            let _ = write!(self.fields, " {}={value:?}", field.name());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{value:?}");
        } else {
            let _ = write!(self.fields, " {}={value:?}", field.name());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing_subscriber::layer::SubscriberExt;

    #[test]
    fn keeps_warnings_and_errors_with_their_fields() {
        let subscriber = tracing_subscriber::registry().with(RecentLog);
        let before = crate::db::now_ms();
        tracing::subscriber::with_default(subscriber, || {
            tracing::info!("not kept");
            tracing::warn!(game = 7, "a round failed");
            tracing::error!(err = "timed out", "couldn't send an email");
        });
        let found = lines(false, Some(before), 10);
        let ours: Vec<&Line> = found.iter().filter(|line| line.target.ends_with("recent_log::tests")).collect();
        assert_eq!(ours.len(), 2, "{found:?}");
        assert_eq!((ours[0].level, ours[0].message.as_str()), ("error", "couldn't send an email err=\"timed out\""));
        assert_eq!((ours[1].level, ours[1].message.as_str()), ("warn", "a round failed game=7"));
        assert!(lines(true, Some(before), 10).iter().all(|line| line.level == "error"));
        let (warnings, errors) = counts(before);
        assert!(warnings >= 1 && errors >= 1);
    }
}

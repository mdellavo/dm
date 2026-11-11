//! Plays a round with Claude (`round`), through the one place that talks to the
//! Messages API (`llm`), counting what it costs (`usage`) and backing off when rate
//! limited (`throttle`). Rounds can be streamed (`stream`), to show the story as
//! it's written.

pub mod llm;
pub mod round;
pub mod stream;
pub mod throttle;
pub mod usage;

pub use threatflux_anthropic_sdk::{Client, Config};

/// The model rounds are played with unless another is chosen.
pub const DEFAULT_MODEL: &str = "claude-opus-5-5";

/// How hard the model thinks, from least to most. Without one, each model uses its
/// own default (`medium` on Opus 5.5, `high` on Sonnet 5.5).
pub const EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

/// An effort setting, checked: one of `EFFORTS`, or none for the model's default.
pub fn effort(value: Option<&str>) -> anyhow::Result<Option<String>> {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(None),
        Some(value) if EFFORTS.contains(&value) => Ok(Some(value.to_string())),
        Some(value) => anyhow::bail!("effort {value:?} isn't one of {}", EFFORTS.join(", ")),
    }
}

/// The API key to play with: `DM_ANTHROPIC_API_KEY`, or failing that
/// `ANTHROPIC_API_KEY`. The DM_ name comes first because Claude Code signs itself
/// in with `ANTHROPIC_API_KEY`, so setting that for development would replace a
/// claude.ai login.
pub fn api_key() -> Option<String> {
    env_first(&["DM_ANTHROPIC_API_KEY", "ANTHROPIC_API_KEY"])
}

/// Another Messages API server, like a test double: `DM_ANTHROPIC_BASE_URL`, or
/// failing that `ANTHROPIC_BASE_URL`, which Claude Code also reads.
pub fn base_url() -> Option<String> {
    env_first(&["DM_ANTHROPIC_BASE_URL", "ANTHROPIC_BASE_URL"])
}

fn env_first(names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| std::env::var(name).ok().filter(|value| !value.trim().is_empty()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn checks_effort_settings() {
        assert_eq!(super::effort(None).unwrap(), None);
        assert_eq!(super::effort(Some(" ")).unwrap(), None);
        assert_eq!(super::effort(Some("low")).unwrap().as_deref(), Some("low"));
        assert!(super::effort(Some("LOW")).is_err());
        assert!(super::effort(Some("extreme")).is_err());
    }
}

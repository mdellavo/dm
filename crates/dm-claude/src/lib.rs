//! Plays a round with Claude (`round`), through the one place that talks to the
//! Messages API (`llm`), counting what it costs (`usage`) and backing off when rate
//! limited (`throttle`).

pub mod llm;
pub mod round;
pub mod throttle;
pub mod usage;

pub use threatflux_anthropic_sdk::{Client, Config};

/// The model rounds are played with unless another is chosen.
pub const DEFAULT_MODEL: &str = "claude-opus-5-5";

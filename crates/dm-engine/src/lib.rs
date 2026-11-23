//! The game, with no IO: the world and the checked changes Claude makes to it
//! (`state`), the tools a round is played with (`tools`), what things can look like
//! (`looks`), what the party can see (`fog`), characters' sheets (`sheet`), and the game records and the prompt built from them (`game`).
//!
//! Forked from matrix-llm-bot's `!dm`. The server stores these types and the
//! frontend draws `GameState`.

pub mod fog;
pub mod checks;
pub mod game;
pub mod journal;
pub mod looks;
pub mod sets;
pub mod sheet;
pub mod state;
pub mod tools;

/// The DM's system prompt.
pub const PROMPT: &str = include_str!("prompt.md");

//! Resenha: simultaneous creative writing and anonymous collective voting.
mod settings;
pub use settings::{Settings, SCORE_SCALE};

pub const GAME_ID: &str = "resenha";
pub const GAME_NAME: &str = "Resenha";
pub const GAME_PATH: &str = "resenha";
pub const MIN_PLAYERS: u32 = 3;
pub const MAX_PLAYERS: u32 = 16;
pub const ACTION_ANSWER: &str = "resenha:answer";
pub const ACTION_DRAFT: &str = "resenha:draft";
pub const ACTION_CONTINUE: &str = "resenha:continue";
pub const ACTION_VOTE: &str = "resenha:vote";
pub const ACTION_SKIP: &str = "resenha:skip";

#[cfg(feature = "server")]
pub mod catalog;
#[cfg(feature = "server")]
pub mod engine;
#[cfg(feature = "server")]
pub mod module;

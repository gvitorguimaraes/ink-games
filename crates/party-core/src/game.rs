use std::collections::HashMap;
use std::sync::Arc;

use party_types::{AvailableAction, GameInfo, PlatformPhase};
use serde_json::Value;

use crate::error::CoreError;
use crate::model::Player;

pub struct GameActionContext<'a> {
    pub player_id: &'a str,
    pub players: &'a [Player],
    pub match_state: &'a mut Value,
    pub payload: &'a Value,
    pub action_id: &'a str,
    pub database: &'a rusqlite::Connection,
    consume_once: &'a mut dyn FnMut(&str) -> Result<(), CoreError>,
}

impl GameActionContext<'_> {
    pub fn consume_once(&mut self, action_key: &str) -> Result<(), CoreError> {
        (self.consume_once)(action_key)
    }
}

pub enum GameActionResult {
    Continue,
    Finished,
}

pub struct StartContext<'a> {
    pub room_id: &'a str,
    pub players: &'a [Player],
    pub settings: &'a Value,
    pub database: &'a rusqlite::Connection,
}

/// A stable key identifies the current stage within the match. It must change
/// on every transition, including repeated stages in different rounds.
pub struct PhaseTimer {
    pub key: String,
    pub duration_ms: u64,
}

pub struct TimeoutContext<'a> {
    pub room_id: &'a str,
    pub players: &'a [Player],
    pub match_state: &'a mut Value,
    pub phase_key: &'a str,
    pub database: &'a rusqlite::Connection,
}

/// Module persistence performed here participates in the core SQLite
/// transaction. Do not acquire another write connection inside this hook.
pub struct MatchEndContext<'a> {
    pub room_id: &'a str,
    pub match_state: &'a Value,
    pub database: &'a rusqlite::Connection,
}

pub trait GameModule: Send + Sync {
    fn info(&self) -> GameInfo;
    fn start(&self, ctx: StartContext<'_>) -> Result<Value, CoreError>;
    fn on_match_end(&self, _ctx: MatchEndContext<'_>) -> Result<(), CoreError> {
        Ok(())
    }
    fn validate_settings(&self, _settings: &Value) -> Result<(), CoreError> {
        Ok(())
    }
    /// Default configuration displayed by the lobby and used for missing keys.
    fn default_settings(&self) -> Value {
        serde_json::json!({})
    }
    fn phase_timer(&self, _match_state: &Value) -> Option<PhaseTimer> {
        None
    }
    fn on_timeout(&self, _ctx: TimeoutContext<'_>) -> Result<GameActionResult, CoreError> {
        Err(CoreError::Game("jogo sem transicao por prazo".into()))
    }
    fn handle_action(&self, ctx: GameActionContext<'_>) -> Result<GameActionResult, CoreError>;
    fn public_state(&self, match_state: &Value, phase: &PlatformPhase) -> Value;
    fn player_state(&self, match_state: &Value, player_id: &str, phase: &PlatformPhase) -> Value;
    fn available_actions(
        &self,
        match_state: &Value,
        player_id: &str,
        phase: &PlatformPhase,
    ) -> Vec<AvailableAction>;
    fn results(&self, match_state: &Value) -> Value;
}

#[derive(Clone, Default)]
pub struct GameRegistry {
    games: HashMap<String, Arc<dyn GameModule>>,
}

impl GameRegistry {
    pub fn new() -> Self {
        Self {
            games: HashMap::new(),
        }
    }

    pub fn register(&mut self, module: Arc<dyn GameModule>) {
        let id = module.info().id;
        self.games.insert(id, module);
    }

    pub fn get(&self, id: &str) -> Result<Arc<dyn GameModule>, CoreError> {
        self.games.get(id).cloned().ok_or(CoreError::UnknownGame)
    }

    pub fn list(&self) -> Vec<GameInfo> {
        let mut games: Vec<_> = self.games.values().map(|g| g.info()).collect();
        games.sort_by(|a, b| a.name.cmp(&b.name));
        games
    }
}

pub fn make_action_context<'a>(
    player_id: &'a str,
    players: &'a [Player],
    match_state: &'a mut Value,
    payload: &'a Value,
    action_id: &'a str,
    database: &'a rusqlite::Connection,
    consume_once: &'a mut dyn FnMut(&str) -> Result<(), CoreError>,
) -> GameActionContext<'a> {
    GameActionContext {
        player_id,
        players,
        match_state,
        payload,
        action_id,
        database,
        consume_once,
    }
}

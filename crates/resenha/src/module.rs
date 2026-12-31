use party_core::{
    AvailableAction, CoreError, GameActionContext, GameActionResult, GameInfo, GameModule,
    PhaseTimer, PlatformPhase, StartContext, TimeoutContext,
};
use serde_json::{json, Value};

use crate::{
    engine::{Question, RoundPlan, State, WordPair},
    Settings, ACTION_ANSWER, ACTION_CONTINUE, ACTION_DRAFT, ACTION_SKIP, ACTION_VOTE, GAME_ID,
    GAME_NAME, GAME_PATH, MAX_PLAYERS, MIN_PLAYERS,
};

/// The initial content catalog is injected. This keeps content generation and
/// curation independent of gameplay and makes tests reproducible.
pub struct Resenha {
    questions: Vec<Question>,
    pairs: Vec<WordPair>,
}

impl Resenha {
    pub fn new(questions: Vec<Question>, pairs: Vec<WordPair>) -> Self {
        Self { questions, pairs }
    }
}

fn parse_settings(value: &Value) -> Result<Settings, CoreError> {
    let settings: Settings =
        serde_json::from_value(value.clone()).map_err(|_| CoreError::InvalidSettings)?;
    if !settings.is_valid() {
        return Err(CoreError::InvalidSettings);
    }
    Ok(settings)
}

fn parse_state(value: &Value) -> Result<State, CoreError> {
    Ok(serde_json::from_value(value.clone())?)
}

// Record the question at the exact transition in which it becomes visible,
// in the same SQLite transaction as match state and deadline. Even cancelling
// a match cannot cause an already displayed question to be repeated.
fn remember_current_question(
    db: &rusqlite::Connection,
    room_id: &str,
    state: &State,
) -> Result<(), CoreError> {
    if let RoundPlan::Normal { question } = &state.plan[state.round] {
        db.execute(
            "INSERT INTO resenha_room_questions(room_id, question_id) VALUES (?1, ?2)",
            [room_id, &question.id],
        )?;
    }
    Ok(())
}

impl GameModule for Resenha {
    fn info(&self) -> GameInfo {
        GameInfo {
            id: GAME_ID.into(),
            name: GAME_NAME.into(),
            path: GAME_PATH.into(),
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
        }
    }

    fn default_settings(&self) -> Value {
        json!(Settings::default())
    }

    fn validate_settings(&self, settings: &Value) -> Result<(), CoreError> {
        parse_settings(settings).map(|_| ())
    }

    fn start(&self, ctx: StartContext<'_>) -> Result<Value, CoreError> {
        let settings = parse_settings(ctx.settings)?;
        ctx.database.execute_batch(
            "CREATE TABLE IF NOT EXISTS resenha_room_questions (
                room_id TEXT NOT NULL, question_id TEXT NOT NULL,
                PRIMARY KEY(room_id, question_id)
            )",
        )?;
        let mut statement = ctx
            .database
            .prepare("SELECT question_id FROM resenha_room_questions WHERE room_id = ?1")?;
        let used = statement
            .query_map([ctx.room_id], |row| row.get::<_, String>(0))?
            .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
        let questions = self
            .questions
            .iter()
            .filter(|q| !used.contains(&q.id))
            .cloned()
            .collect();
        let state = State::start(
            settings,
            ctx.players.iter().map(|p| p.id.clone()).collect(),
            questions,
            self.pairs.clone(),
            &mut rand::thread_rng(),
        )?;
        remember_current_question(ctx.database, ctx.room_id, &state)?;
        Ok(serde_json::to_value(state)?)
    }

    fn phase_timer(&self, match_state: &Value) -> Option<PhaseTimer> {
        let state = parse_state(match_state).ok()?;
        Some(PhaseTimer {
            key: state.phase_key(),
            duration_ms: u64::from(state.duration_seconds()?) * 1000,
        })
    }

    fn handle_action(&self, mut ctx: GameActionContext<'_>) -> Result<GameActionResult, CoreError> {
        let mut state = parse_state(ctx.match_state)?;
        let result = state.apply(
            ctx.player_id,
            ctx.action_id,
            ctx.payload,
            &mut rand::thread_rng(),
        )?;
        // Answer and skip (or vote and skip) share the same once-only key.
        // The core scopes this key to the persisted phase ID.
        if ctx.action_id != ACTION_DRAFT {
            ctx.consume_once("participation")?;
        }
        *ctx.match_state = serde_json::to_value(state)?;
        Ok(result)
    }

    fn on_timeout(&self, ctx: TimeoutContext<'_>) -> Result<GameActionResult, CoreError> {
        let mut state = parse_state(ctx.match_state)?;
        if state.phase_key() != ctx.phase_key {
            return Err(CoreError::StalePhase);
        }
        let previous = state.round;
        let outcome = state.advance(&mut rand::thread_rng())?;
        if previous != state.round {
            remember_current_question(ctx.database, ctx.room_id, &state)?;
        }
        *ctx.match_state = serde_json::to_value(state)?;
        Ok(outcome)
    }

    fn public_state(&self, match_state: &Value, phase: &PlatformPhase) -> Value {
        let Ok(state) = parse_state(match_state) else {
            return Value::Null;
        };
        match phase {
            PlatformPhase::Playing => state.public(),
            // In particular, ending a match during writing/voting must not
            // reveal unfinished work or authors of unscored entries.
            PlatformPhase::Results => {
                json!({"stage": "finished", "scores": state.scores, "score_scale": crate::SCORE_SCALE})
            }
            _ => Value::Null,
        }
    }

    fn player_state(&self, match_state: &Value, player_id: &str, phase: &PlatformPhase) -> Value {
        if *phase != PlatformPhase::Playing {
            return Value::Null;
        }
        parse_state(match_state)
            .map(|state| state.private(player_id))
            .unwrap_or(Value::Null)
    }

    fn available_actions(
        &self,
        match_state: &Value,
        player_id: &str,
        phase: &PlatformPhase,
    ) -> Vec<AvailableAction> {
        if *phase != PlatformPhase::Playing {
            return vec![];
        }
        let Ok(state) = parse_state(match_state) else {
            return vec![];
        };
        state
            .action_ids(player_id)
            .into_iter()
            .map(|id| AvailableAction {
                id: id.into(),
                label: match id {
                    ACTION_ANSWER => "Enviar resposta",
                    ACTION_DRAFT => "Salvar rascunho",
                    ACTION_CONTINUE => "Enviar continuação",
                    ACTION_VOTE => "Votar",
                    ACTION_SKIP => "Pular",
                    _ => unreachable!(),
                }
                .into(),
            })
            .collect()
    }

    fn results(&self, match_state: &Value) -> Value {
        parse_state(match_state)
            .map(|state| state.results())
            .unwrap_or(Value::Null)
    }
}

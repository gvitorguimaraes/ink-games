use std::path::PathBuf;
use std::sync::Arc;

use party_core::Player;
use party_core::{
    AvailableAction, CoreError, GameActionContext, GameActionResult, GameInfo, GameModule,
    MatchEndContext, PlatformPhase, StartContext,
};
use rand::seq::SliceRandom;
use serde_json::Value;

use crate::engine::{
    apply_vote, close_voting, next_round, parse_state, player_private, public_view, results_view,
    rounds_from_settings, start_match, to_value, used_ids_for_history, EngineError, EngineOutcome,
    Question, Stage, ACTION_CLOSE_VOTING, ACTION_NEXT_ROUND, ACTION_VOTE, GAME_ID, GAME_NAME,
    GAME_PATH, MAX_PLAYERS, MIN_PLAYERS,
};
use crate::store::QuestionStore;

pub struct AmigosDeMerda {
    store: Arc<QuestionStore>,
}

impl AmigosDeMerda {
    pub fn new(database_path: PathBuf) -> Result<Self, CoreError> {
        let store =
            QuestionStore::open(&database_path).map_err(|err| CoreError::Game(err.to_string()))?;
        Ok(Self {
            store: Arc::new(store),
        })
    }

    pub fn store(&self) -> Arc<QuestionStore> {
        self.store.clone()
    }

    fn pick_question(
        &self,
        database: &rusqlite::Connection,
        room_id: &str,
        extra_exclude: &[i64],
    ) -> Result<Question, CoreError> {
        let mut unused = QuestionStore::unused_for_room_on(database, room_id)
            .map_err(|err| CoreError::Game(err.to_string()))?;
        unused.retain(|q| !extra_exclude.contains(&q.id));
        unused.shuffle(&mut rand::thread_rng());
        unused
            .into_iter()
            .next()
            .ok_or_else(|| CoreError::Game("perguntas insuficientes".into()))
    }
}

impl GameModule for AmigosDeMerda {
    fn info(&self) -> GameInfo {
        GameInfo {
            id: GAME_ID.into(),
            name: GAME_NAME.into(),
            path: GAME_PATH.into(),
            min_players: MIN_PLAYERS,
            max_players: MAX_PLAYERS,
        }
    }

    fn validate_settings(&self, settings: &Value) -> Result<(), CoreError> {
        rounds_from_settings(settings).map_err(map_engine)?;
        Ok(())
    }

    fn default_settings(&self) -> Value {
        serde_json::json!({"rounds": crate::engine::DEFAULT_ROUNDS})
    }

    fn start(&self, ctx: StartContext<'_>) -> Result<Value, CoreError> {
        let rounds = rounds_from_settings(ctx.settings).map_err(map_engine)?;
        let unused = QuestionStore::unused_for_room_on(ctx.database, ctx.room_id)
            .map_err(|err| CoreError::Game(err.to_string()))?;
        if unused.len() < rounds as usize {
            return Err(CoreError::Game(
                "perguntas insuficientes para as rodadas escolhidas".into(),
            ));
        }
        let question = self.pick_question(ctx.database, ctx.room_id, &[])?;
        let ids = player_ids(ctx.players);
        let host_id = ctx
            .players
            .iter()
            .find(|p| p.is_host)
            .map(|p| p.id.as_str())
            .unwrap_or("");
        let state = start_match(&ids, host_id, ctx.settings, question).map_err(map_engine)?;
        Ok(to_value(&state))
    }

    fn on_match_end(&self, ctx: MatchEndContext<'_>) -> Result<(), CoreError> {
        if ctx.match_state.is_null() {
            return Ok(());
        }
        let state = parse_state(ctx.match_state).map_err(map_engine)?;
        let ids = used_ids_for_history(&state);
        QuestionStore::append_used_on(ctx.database, ctx.room_id, &ids)
            .map_err(|err| CoreError::Game(err.to_string()))?;
        Ok(())
    }

    fn handle_action(&self, mut ctx: GameActionContext<'_>) -> Result<GameActionResult, CoreError> {
        let mut state = parse_state(ctx.match_state).map_err(map_engine)?;
        let ids = player_ids(ctx.players);
        let is_host = ctx.player_id == state.host_id;
        let room_id = ctx
            .players
            .first()
            .map(|p| p.room_id.as_str())
            .unwrap_or("");
        let outcome = match ctx.action_id {
            ACTION_VOTE => {
                let target = ctx
                    .payload
                    .get("target_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| CoreError::Game("alvo obrigatório".into()))?;
                if ctx.player_id == target {
                    return Err(CoreError::SelfTarget);
                }
                if state.votes.contains_key(ctx.player_id) {
                    return Err(CoreError::DuplicateAction);
                }
                ctx.consume_once(&format!("vote:{}", state.round_index))?;
                apply_vote(&mut state, ctx.player_id, target, &ids).map_err(map_engine)?
            }
            ACTION_CLOSE_VOTING => {
                if !is_host {
                    return Err(CoreError::NotHost);
                }
                ctx.consume_once(&format!("close:{}", state.round_index))?;
                close_voting(&mut state, &ids).map_err(map_engine)?
            }
            ACTION_NEXT_ROUND => {
                if !is_host {
                    return Err(CoreError::NotHost);
                }
                ctx.consume_once(&format!("next:{}", state.round_index))?;
                let next = if state.round_index >= state.rounds_total {
                    None
                } else {
                    match self.pick_question(ctx.database, room_id, &state.used_in_match) {
                        Ok(q) => Some(q),
                        Err(_) => None,
                    }
                };
                next_round(&mut state, &ids, next).map_err(map_engine)?
            }
            _ => return Err(CoreError::Game("ação desconhecida".into())),
        };
        *ctx.match_state = to_value(&state);
        Ok(match outcome {
            EngineOutcome::Continue => GameActionResult::Continue,
            EngineOutcome::MatchFinished => GameActionResult::Finished,
        })
    }

    fn public_state(&self, match_state: &Value, _phase: &PlatformPhase) -> Value {
        let Ok(state) = parse_state(match_state) else {
            return Value::Null;
        };
        let ids: Vec<String> = state.scores.keys().cloned().collect();
        public_view(&state, &ids)
    }

    fn player_state(&self, match_state: &Value, player_id: &str, _phase: &PlatformPhase) -> Value {
        let Ok(state) = parse_state(match_state) else {
            return Value::Null;
        };
        player_private(&state, player_id)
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
        let mut actions = Vec::new();
        let is_host = player_id == state.host_id;
        match state.stage {
            Stage::Voting => {
                if !state.votes.contains_key(player_id) {
                    actions.push(AvailableAction {
                        id: ACTION_VOTE.into(),
                        label: "Votar".into(),
                    });
                }
                if is_host {
                    actions.push(AvailableAction {
                        id: ACTION_CLOSE_VOTING.into(),
                        label: "Encerrar votação".into(),
                    });
                }
            }
            Stage::Reveal => {
                if is_host {
                    actions.push(AvailableAction {
                        id: ACTION_NEXT_ROUND.into(),
                        label: if state.round_index >= state.rounds_total {
                            "Ver resultado final".into()
                        } else {
                            "Próxima rodada".into()
                        },
                    });
                }
            }
        }
        actions
    }

    fn results(&self, match_state: &Value) -> Value {
        let Ok(state) = parse_state(match_state) else {
            return Value::Null;
        };
        let ids: Vec<String> = state.scores.keys().cloned().collect();
        results_view(&state, &ids)
    }
}

fn player_ids(players: &[Player]) -> Vec<String> {
    players.iter().map(|p| p.id.clone()).collect()
}

fn map_engine(err: EngineError) -> CoreError {
    match err {
        EngineError::SelfVote => CoreError::SelfTarget,
        EngineError::DuplicateVote => CoreError::DuplicateAction,
        EngineError::WrongStage => CoreError::WrongPhase,
        EngineError::InvalidRounds => CoreError::InvalidSettings,
        other => CoreError::Game(format!("{other:?}")),
    }
}

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const GAME_ID: &str = "amigos-de-merda";
pub const GAME_NAME: &str = "Sócios de merda";
pub const GAME_PATH: &str = "amigos-de-merda";
pub const MIN_PLAYERS: u32 = 2;
pub const MAX_PLAYERS: u32 = 16;
pub const MIN_ROUNDS: u32 = 10;
pub const MAX_ROUNDS: u32 = 50;
pub const DEFAULT_ROUNDS: u32 = 10;

pub const ACTION_VOTE: &str = "vote";
pub const ACTION_CLOSE_VOTING: &str = "close_voting";
pub const ACTION_NEXT_ROUND: &str = "next_round";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Voting,
    Reveal,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MatchState {
    pub rounds_total: u32,
    pub round_index: u32,
    pub host_id: String,
    pub stage: Stage,
    pub current_question_id: i64,
    pub current_question: String,
    pub votes: HashMap<String, String>,
    pub scores: HashMap<String, u32>,
    pub used_in_match: Vec<i64>,
    pub round_tally: HashMap<String, u32>,
    pub round_leaders: Vec<String>,
    #[serde(default)]
    pub scored_questions: HashMap<String, Vec<ScoredQuestion>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScoredQuestion {
    pub round: u32,
    pub question: String,
    pub points: u32,
}

#[derive(Clone, Debug)]
pub struct Question {
    pub id: i64,
    pub text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum EngineError {
    InvalidRounds,
    NotEnoughQuestions,
    WrongStage,
    SelfVote,
    DuplicateVote,
    InvalidTarget,
    UnknownAction,
    EmptyState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineOutcome {
    Continue,
    MatchFinished,
}

pub fn rounds_from_settings(settings: &Value) -> Result<u32, EngineError> {
    if settings.as_object().map(|o| o.is_empty()).unwrap_or(true) {
        return Ok(DEFAULT_ROUNDS);
    }
    let rounds = settings
        .get("rounds")
        .and_then(Value::as_u64)
        .and_then(|rounds| u32::try_from(rounds).ok())
        .ok_or(EngineError::InvalidRounds)?;
    if (MIN_ROUNDS..=MAX_ROUNDS).contains(&rounds) {
        Ok(rounds)
    } else {
        Err(EngineError::InvalidRounds)
    }
}

pub fn start_match(
    player_ids: &[String],
    host_id: &str,
    settings: &Value,
    question: Question,
) -> Result<MatchState, EngineError> {
    let rounds_total = rounds_from_settings(settings)?;
    Ok(new_round_state(
        player_ids,
        host_id,
        rounds_total,
        1,
        question,
        HashMap::from_iter(player_ids.iter().map(|id| (id.clone(), 0))),
        Vec::new(),
        HashMap::new(),
    ))
}

pub fn apply_vote(
    state: &mut MatchState,
    player_id: &str,
    target_id: &str,
    player_ids: &[String],
) -> Result<EngineOutcome, EngineError> {
    if state.stage != Stage::Voting {
        return Err(EngineError::WrongStage);
    }
    if player_id == target_id {
        return Err(EngineError::SelfVote);
    }
    if !player_ids.iter().any(|id| id == target_id) {
        return Err(EngineError::InvalidTarget);
    }
    if state.votes.contains_key(player_id) {
        return Err(EngineError::DuplicateVote);
    }
    state
        .votes
        .insert(player_id.to_string(), target_id.to_string());
    if state.votes.len() == player_ids.len() {
        close_voting(state, player_ids)?;
    }
    Ok(EngineOutcome::Continue)
}

pub fn close_voting(
    state: &mut MatchState,
    player_ids: &[String],
) -> Result<EngineOutcome, EngineError> {
    if state.stage != Stage::Voting {
        return Err(EngineError::WrongStage);
    }
    let mut tally = HashMap::new();
    for id in player_ids {
        tally.insert(id.clone(), 0_u32);
    }
    for target in state.votes.values() {
        if let Some(count) = tally.get_mut(target) {
            *count += 1;
        }
    }
    for (id, count) in &tally {
        *state.scores.entry(id.clone()).or_insert(0) += *count;
        if *count > 0 {
            state
                .scored_questions
                .entry(id.clone())
                .or_default()
                .push(ScoredQuestion {
                    round: state.round_index,
                    question: state.current_question.clone(),
                    points: *count,
                });
        }
    }
    let max = tally.values().copied().max().unwrap_or(0);
    let leaders = if max == 0 {
        Vec::new()
    } else {
        tally
            .iter()
            .filter(|(_, c)| **c == max)
            .map(|(id, _)| id.clone())
            .collect()
    };
    state.round_tally = tally;
    state.round_leaders = leaders;
    state.stage = Stage::Reveal;
    Ok(EngineOutcome::Continue)
}

pub fn next_round(
    state: &mut MatchState,
    player_ids: &[String],
    next_question: Option<Question>,
) -> Result<EngineOutcome, EngineError> {
    if state.stage != Stage::Reveal {
        return Err(EngineError::WrongStage);
    }
    if state.round_index >= state.rounds_total {
        return Ok(EngineOutcome::MatchFinished);
    }
    let Some(question) = next_question else {
        return Ok(EngineOutcome::MatchFinished);
    };
    let scores = state.scores.clone();
    let scored_questions = state.scored_questions.clone();
    let mut used = state.used_in_match.clone();
    if !used.contains(&state.current_question_id) {
        used.push(state.current_question_id);
    }
    *state = new_round_state(
        player_ids,
        &state.host_id,
        state.rounds_total,
        state.round_index + 1,
        question,
        scores,
        used,
        scored_questions,
    );
    Ok(EngineOutcome::Continue)
}

#[allow(dead_code)]
pub fn discard_open_round(state: &mut MatchState) {
    if state.stage == Stage::Voting && !state.used_in_match.contains(&state.current_question_id) {
        state.used_in_match.push(state.current_question_id);
    }
}

pub fn used_ids_for_history(state: &MatchState) -> Vec<i64> {
    let mut ids = state.used_in_match.clone();
    if !ids.contains(&state.current_question_id) {
        ids.push(state.current_question_id);
    }
    ids
}

pub fn public_view(state: &MatchState, player_ids: &[String]) -> Value {
    let standings = standings(state, player_ids);
    let mut voted = Vec::new();
    let mut pending = Vec::new();
    for id in player_ids {
        if state.votes.contains_key(id) {
            voted.push(id.clone());
        } else {
            pending.push(id.clone());
        }
    }
    let mut body = json!({
        "question_id": state.current_question_id,
        "question": state.current_question,
        "round": state.round_index,
        "rounds_total": state.rounds_total,
        "stage": match state.stage {
            Stage::Voting => "voting",
            Stage::Reveal => "reveal",
        },
        "standings": standings,
        "voted": voted,
        "pending": pending,
    });
    if state.stage == Stage::Reveal {
        body["round_tally"] = json!(state.round_tally);
        body["round_leaders"] = json!(state.round_leaders);
    }
    body
}

pub fn player_private(state: &MatchState, player_id: &str) -> Value {
    json!({
        "submitted": state.votes.contains_key(player_id),
        "scored_questions": state
            .scored_questions
            .get(player_id)
            .cloned()
            .unwrap_or_default()
    })
}

pub fn results_view(state: &MatchState, player_ids: &[String]) -> Value {
    let standings = standings(state, player_ids);
    let max = standings
        .iter()
        .filter_map(|row| row.get("score").and_then(Value::as_u64))
        .max()
        .unwrap_or(0);
    let winners: Vec<Value> = standings
        .iter()
        .filter(|row| row.get("score").and_then(Value::as_u64) == Some(max))
        .cloned()
        .collect();
    json!({
        "standings": standings,
        "winners": winners,
        "rounds_played": state.round_index,
    })
}

pub fn parse_state(value: &Value) -> Result<MatchState, EngineError> {
    serde_json::from_value(value.clone()).map_err(|_| EngineError::EmptyState)
}

pub fn to_value(state: &MatchState) -> Value {
    serde_json::to_value(state).unwrap_or(Value::Null)
}

pub fn parse_id_list(raw: &str) -> Vec<i64> {
    raw.split(',')
        .filter_map(|part| {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                None
            } else {
                trimmed.parse().ok()
            }
        })
        .collect()
}

pub fn join_id_list(ids: &[i64]) -> String {
    ids.iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

pub fn merge_used(previous: &[i64], extra: &[i64]) -> Vec<i64> {
    let mut out = previous.to_vec();
    for id in extra {
        if !out.contains(id) {
            out.push(*id);
        }
    }
    out
}

fn new_round_state(
    player_ids: &[String],
    host_id: &str,
    rounds_total: u32,
    round_index: u32,
    question: Question,
    scores: HashMap<String, u32>,
    mut used_in_match: Vec<i64>,
    scored_questions: HashMap<String, Vec<ScoredQuestion>>,
) -> MatchState {
    if !used_in_match.contains(&question.id) {
        used_in_match.push(question.id);
    }
    let mut round_tally = HashMap::new();
    for id in player_ids {
        round_tally.insert(id.clone(), 0);
    }
    MatchState {
        rounds_total,
        round_index,
        host_id: host_id.to_string(),
        stage: Stage::Voting,
        current_question_id: question.id,
        current_question: question.text,
        votes: HashMap::new(),
        scores,
        used_in_match,
        round_tally,
        round_leaders: Vec::new(),
        scored_questions,
    }
}

fn standings(state: &MatchState, player_ids: &[String]) -> Vec<Value> {
    let mut rows: Vec<(String, u32)> = player_ids
        .iter()
        .map(|id| (id.clone(), state.scores.get(id).copied().unwrap_or(0)))
        .collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    rows.into_iter()
        .map(|(id, score)| json!({ "player_id": id, "score": score }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(id: i64) -> Question {
        Question {
            id,
            text: format!("Pergunta {id}"),
        }
    }

    fn players() -> Vec<String> {
        vec!["a".into(), "b".into(), "c".into()]
    }

    fn started() -> MatchState {
        start_match(&players(), "a", &json!({ "rounds": 10 }), q(1)).unwrap()
    }

    #[test]
    fn default_and_invalid_rounds() {
        assert_eq!(rounds_from_settings(&json!({})).unwrap(), 10);
        assert!(rounds_from_settings(&json!({ "rounds": 9 })).is_err());
        assert!(rounds_from_settings(&json!({ "rounds": 51 })).is_err());
        assert!(rounds_from_settings(&json!({ "rounds": 4_294_967_306_u64 })).is_err());
        assert_eq!(rounds_from_settings(&json!({ "rounds": 10 })).unwrap(), 10);
        assert_eq!(rounds_from_settings(&json!({ "rounds": 50 })).unwrap(), 50);
    }

    #[test]
    fn cannot_vote_self_or_twice() {
        let mut state = started();
        assert_eq!(
            apply_vote(&mut state, "a", "a", &players()),
            Err(EngineError::SelfVote)
        );
        apply_vote(&mut state, "a", "b", &players()).unwrap();
        assert_eq!(
            apply_vote(&mut state, "a", "c", &players()),
            Err(EngineError::DuplicateVote)
        );
    }

    #[test]
    fn public_hides_choices_while_voting() {
        let mut state = started();
        apply_vote(&mut state, "a", "b", &players()).unwrap();
        let public = public_view(&state, &players()).to_string();
        assert!(public.contains("\"pending\""));
        assert!(!public.contains("\"a\":\"b\""));
        assert_eq!(player_private(&state, "a")["submitted"], json!(true));
        assert!(!player_private(&state, "a").to_string().contains("\"b\""));
    }

    #[test]
    fn auto_closes_when_everyone_votes_and_scores() {
        let mut state = started();
        apply_vote(&mut state, "a", "b", &players()).unwrap();
        apply_vote(&mut state, "b", "c", &players()).unwrap();
        apply_vote(&mut state, "c", "b", &players()).unwrap();
        assert_eq!(state.stage, Stage::Reveal);
        assert_eq!(state.scores["b"], 2);
        assert_eq!(state.scores["c"], 1);
        assert_eq!(state.round_leaders, vec!["b".to_string()]);
        assert_eq!(state.scored_questions["b"][0].question, "Pergunta 1");
        assert_eq!(state.scored_questions["b"][0].points, 2);
        assert_eq!(
            player_private(&state, "b")["scored_questions"][0]["points"],
            json!(2)
        );
        assert!(player_private(&state, "a")["scored_questions"]
            .as_array()
            .unwrap()
            .is_empty());
        let public = public_view(&state, &players()).to_string();
        assert!(public.contains("round_tally"));
        assert!(!public.contains("\"a\":\"b\""));
    }

    #[test]
    fn host_can_close_with_zero_votes() {
        let mut state = started();
        close_voting(&mut state, &players()).unwrap();
        assert_eq!(state.stage, Stage::Reveal);
        assert!(state.round_leaders.is_empty());
        assert_eq!(state.scores["a"], 0);
        assert_eq!(state.scores["b"], 0);
    }

    #[test]
    fn ties_keep_multiple_leaders_and_winners() {
        let mut state = started();
        apply_vote(&mut state, "a", "b", &players()).unwrap();
        apply_vote(&mut state, "b", "c", &players()).unwrap();
        apply_vote(&mut state, "c", "a", &players()).unwrap();
        assert_eq!(state.round_leaders.len(), 3);
        let results = results_view(&state, &players());
        assert_eq!(results["winners"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn last_round_next_finishes() {
        let mut state = started();
        state.round_index = 10;
        state.stage = Stage::Reveal;
        let outcome = next_round(&mut state, &players(), Some(q(2))).unwrap();
        assert_eq!(outcome, EngineOutcome::MatchFinished);
    }

    #[test]
    fn missing_question_finishes() {
        let mut state = started();
        close_voting(&mut state, &players()).unwrap();
        let outcome = next_round(&mut state, &players(), None).unwrap();
        assert_eq!(outcome, EngineOutcome::MatchFinished);
    }

    #[test]
    fn used_ids_include_open_round() {
        let state = started();
        let ids = used_ids_for_history(&state);
        assert_eq!(ids, vec![1]);
    }
}

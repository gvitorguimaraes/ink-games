use std::collections::{BTreeMap, BTreeSet};

use party_core::{CoreError, GameActionResult};
use rand::{seq::SliceRandom, Rng};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    Settings, ACTION_ANSWER, ACTION_CONTINUE, ACTION_DRAFT, ACTION_SKIP, ACTION_VOTE, SCORE_SCALE,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Question {
    pub id: String,
    pub text: String,
    pub long: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct WordPair {
    pub id: String,
    pub words: [String; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoundPlan {
    Normal { question: Question },
    Special { pairs: BTreeMap<String, WordPair> },
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Answer,
    BecauseStart,
    BecauseContinuation,
    Vote,
    Reveal,
    Finished,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub text: String,
    pub authors: Vec<String>,
    pub votes: u32,
    pub eligible_votes: u32,
    pub points_per_author: i64,
}

/// A replaceable, private draft for the current writing phase. Sequence
/// numbers prevent delayed requests from overwriting newer text.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Draft {
    pub sequence: u64,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    pub settings: Settings,
    pub players: Vec<String>,
    pub scores: BTreeMap<String, i64>,
    pub plan: Vec<RoundPlan>,
    pub round: usize,
    pub stage: Stage,
    pub openings: BTreeMap<String, Option<String>>,
    pub continuations: BTreeMap<String, Option<String>>,
    #[serde(default)]
    pub drafts: BTreeMap<String, Draft>,
    // Maps each continuation writer to the original writer.
    pub circle: BTreeMap<String, String>,
    pub entries: Vec<Entry>,
    pub votes: BTreeMap<String, Option<String>>,
    pub round_points: BTreeMap<String, i64>,
    pub skipped_reason: Option<String>,
}

impl State {
    pub fn start(
        settings: Settings,
        players: Vec<String>,
        mut questions: Vec<Question>,
        mut pairs: Vec<WordPair>,
        rng: &mut impl Rng,
    ) -> Result<Self, CoreError> {
        if !settings.is_valid() {
            return Err(CoreError::InvalidSettings);
        }
        if players.len() < crate::MIN_PLAYERS as usize {
            return Err(CoreError::TooFewPlayers);
        }
        if players.len() > crate::MAX_PLAYERS as usize {
            return Err(CoreError::TooManyPlayers);
        }
        let special = settings.special_count(players.len()) as usize;
        let normal = settings.rounds as usize - special;
        let mut question_ids = BTreeSet::new();
        questions.retain(|q| {
            !q.id.is_empty() && !q.text.trim().is_empty() && question_ids.insert(q.id.clone())
        });
        let mut pair_ids = BTreeSet::new();
        let mut word_sets = BTreeSet::new();
        pairs.retain(|p| {
            let mut words = [p.words[0].to_lowercase(), p.words[1].to_lowercase()];
            words.sort();
            !p.id.is_empty()
                && p.words
                    .iter()
                    .all(|w| !w.is_empty() && w.chars().all(char::is_alphanumeric))
                && words[0] != words[1]
                && pair_ids.insert(p.id.clone())
                && word_sets.insert(words)
        });
        if questions.len() < normal {
            return Err(CoreError::Game(
                "perguntas de Resenha insuficientes para a partida".into(),
            ));
        }
        if special > 0 && pairs.len() < players.len() {
            return Err(CoreError::Game(
                "pares de palavras insuficientes para o Porque...".into(),
            ));
        }
        let mut bag = vec![true; special];
        bag.extend(std::iter::repeat_n(false, normal));
        bag.shuffle(rng);
        questions.shuffle(rng);
        let plan = bag
            .into_iter()
            .map(|special| {
                if special {
                    pairs.shuffle(rng);
                    RoundPlan::Special {
                        pairs: players.iter().cloned().zip(pairs.iter().cloned()).collect(),
                    }
                } else {
                    RoundPlan::Normal {
                        question: questions.pop().expect("validated question count"),
                    }
                }
            })
            .collect();
        let mut state = Self {
            settings,
            scores: players.iter().cloned().map(|id| (id, 0)).collect(),
            players,
            plan,
            round: 0,
            stage: Stage::Answer,
            openings: BTreeMap::new(),
            continuations: BTreeMap::new(),
            drafts: BTreeMap::new(),
            circle: BTreeMap::new(),
            entries: vec![],
            votes: BTreeMap::new(),
            round_points: BTreeMap::new(),
            skipped_reason: None,
        };
        state.begin_round();
        Ok(state)
    }

    fn begin_round(&mut self) {
        self.stage = match self.plan[self.round] {
            RoundPlan::Normal { .. } => Stage::Answer,
            RoundPlan::Special { .. } => Stage::BecauseStart,
        };
        self.openings.clear();
        self.continuations.clear();
        self.drafts.clear();
        self.circle.clear();
        self.entries.clear();
        self.votes.clear();
        self.round_points = self.players.iter().cloned().map(|id| (id, 0)).collect();
        self.skipped_reason = None;
    }

    pub fn phase_key(&self) -> String {
        format!("round:{}:{:?}", self.round + 1, self.stage)
    }

    pub fn duration_seconds(&self) -> Option<u32> {
        Some(match self.stage {
            Stage::Answer => match &self.plan[self.round] {
                RoundPlan::Normal { question } if question.long => self.settings.long_seconds,
                _ => self.settings.short_seconds,
            },
            Stage::BecauseStart | Stage::BecauseContinuation => self.settings.special_seconds,
            Stage::Vote => self.settings.vote_seconds,
            Stage::Reveal => self.settings.reveal_seconds,
            Stage::Finished => return None,
        })
    }

    fn words_for(&self, player: &str) -> Option<&WordPair> {
        let RoundPlan::Special { pairs } = &self.plan[self.round] else {
            return None;
        };
        match self.stage {
            Stage::BecauseStart => pairs.get(player),
            Stage::BecauseContinuation => self.circle.get(player).and_then(|id| pairs.get(id)),
            _ => None,
        }
    }

    pub fn eligible_entries(&self, player: &str) -> Vec<&Entry> {
        self.entries
            .iter()
            .filter(|e| !e.authors.iter().any(|a| a == player))
            .collect()
    }

    fn can_vote(&self, player: &str) -> bool {
        self.entries
            .iter()
            .any(|e| !e.authors.iter().any(|a| a == player))
    }

    pub fn action_ids(&self, player: &str) -> Vec<&'static str> {
        if !self.players.iter().any(|id| id == player) {
            return vec![];
        }
        match self.stage {
            Stage::Answer | Stage::BecauseStart if !self.openings.contains_key(player) => {
                vec![ACTION_ANSWER, ACTION_DRAFT, ACTION_SKIP]
            }
            Stage::BecauseContinuation if !self.continuations.contains_key(player) => {
                vec![ACTION_CONTINUE, ACTION_DRAFT, ACTION_SKIP]
            }
            Stage::Vote if self.can_vote(player) && !self.votes.contains_key(player) => {
                vec![ACTION_VOTE, ACTION_SKIP]
            }
            _ => vec![],
        }
    }

    pub fn apply(
        &mut self,
        player: &str,
        action: &str,
        payload: &Value,
        rng: &mut impl Rng,
    ) -> Result<GameActionResult, CoreError> {
        if !self.action_ids(player).contains(&action) {
            let submitted = match self.stage {
                Stage::Answer | Stage::BecauseStart => self.openings.contains_key(player),
                Stage::BecauseContinuation => self.continuations.contains_key(player),
                Stage::Vote => self.votes.contains_key(player),
                _ => false,
            };
            return Err(if submitted {
                CoreError::DuplicateAction
            } else {
                CoreError::WrongPhase
            });
        }
        if action == ACTION_DRAFT {
            return self.save_draft(player, payload);
        }
        let skip = action == ACTION_SKIP;
        match self.stage {
            Stage::Answer | Stage::BecauseStart | Stage::BecauseContinuation => {
                let text = if skip {
                    None
                } else {
                    let text = payload
                        .get("text")
                        .and_then(Value::as_str)
                        .ok_or_else(|| CoreError::Game("texto obrigatório".into()))?;
                    Some(self.validate_response(player, text)?)
                };
                let target = if self.stage == Stage::BecauseContinuation {
                    &mut self.continuations
                } else {
                    &mut self.openings
                };
                target.insert(player.into(), text);
                // Explicit confirmation or skip wins over any autosaved draft.
                self.drafts.remove(player);
                if target.len() == self.players.len() {
                    return self.advance(rng);
                }
            }
            Stage::Vote => {
                let vote = if skip {
                    None
                } else {
                    let id = payload
                        .get("entry_id")
                        .and_then(Value::as_str)
                        .ok_or_else(|| CoreError::Game("resposta obrigatória".into()))?;
                    let entry = self
                        .entries
                        .iter()
                        .find(|e| e.id == id)
                        .ok_or_else(|| CoreError::Game("resposta inexistente".into()))?;
                    if entry.authors.iter().any(|a| a == player) {
                        return Err(CoreError::SelfTarget);
                    }
                    Some(id.to_owned())
                };
                self.votes.insert(player.into(), vote);
                if self
                    .players
                    .iter()
                    .all(|p| !self.can_vote(p) || self.votes.contains_key(p))
                {
                    return self.advance(rng);
                }
            }
            _ => return Err(CoreError::WrongPhase),
        }
        Ok(GameActionResult::Continue)
    }

    fn save_draft(&mut self, player: &str, payload: &Value) -> Result<GameActionResult, CoreError> {
        let sequence = payload
            .get("sequence")
            .and_then(Value::as_u64)
            .filter(|&n| n > 0)
            .ok_or_else(|| CoreError::Game("versão do rascunho inválida".into()))?;
        let text = payload
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| CoreError::Game("texto obrigatório".into()))?;
        // Empty drafts are meaningful: the player may have erased the answer.
        // Special-round words are checked only when confirming/finalizing.
        if text.chars().count() > self.settings.max_chars as usize {
            return Err(CoreError::Game("rascunho acima do limite".into()));
        }
        if self
            .drafts
            .get(player)
            .is_none_or(|old| sequence > old.sequence)
        {
            self.drafts.insert(
                player.to_owned(),
                Draft {
                    sequence,
                    text: text.to_owned(),
                },
            );
        }
        Ok(GameActionResult::Continue)
    }

    fn validate_response(&self, player: &str, text: &str) -> Result<String, CoreError> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > self.settings.max_chars as usize {
            return Err(CoreError::Game("resposta vazia ou acima do limite".into()));
        }
        let text = if self.stage == Stage::BecauseStart {
            strip_connector(text)
        } else {
            text.to_owned()
        };
        if self.stage == Stage::BecauseStart {
            let words = self.words_for(player).ok_or(CoreError::WrongPhase)?;
            let tokens: BTreeSet<_> = text
                .split(|c: char| !c.is_alphanumeric())
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
                .collect();
            if !words
                .words
                .iter()
                .all(|w| tokens.contains(&w.to_lowercase()))
            {
                return Err(CoreError::Game("use as duas palavras recebidas".into()));
            }
        }
        Ok(text)
    }

    /// Called only by the server, either when everybody has acted or at a deadline.
    pub fn advance(&mut self, rng: &mut impl Rng) -> Result<GameActionResult, CoreError> {
        match self.stage {
            Stage::Answer => {
                self.finish_writing();
                self.entries = self
                    .openings
                    .iter()
                    .filter_map(|(id, text)| {
                        text.as_ref().map(|t| entry(t.clone(), vec![id.clone()]))
                    })
                    .collect();
                self.begin_voting(rng);
            }
            Stage::BecauseStart => {
                self.finish_writing();
                let mut ring = self.players.clone();
                ring.shuffle(rng);
                self.circle = (0..ring.len())
                    .map(|i| (ring[(i + 1) % ring.len()].clone(), ring[i].clone()))
                    .collect();
                self.stage = Stage::BecauseContinuation;
            }
            Stage::BecauseContinuation => {
                self.finish_writing();
                self.entries = self
                    .circle
                    .iter()
                    .filter_map(|(writer, original)| {
                        let opening = self.openings.get(original)?.as_ref()?;
                        let continuation = self.continuations.get(writer)?.as_ref()?;
                        Some(entry(
                            format!("{opening} porque {continuation}"),
                            vec![original.clone(), writer.clone()],
                        ))
                    })
                    .collect();
                self.begin_voting(rng);
            }
            Stage::Vote => {
                for id in &self.players {
                    self.votes.entry(id.clone()).or_insert(None);
                }
                self.score_round();
                self.stage = Stage::Reveal;
            }
            Stage::Reveal => {
                if self.round + 1 == self.plan.len() {
                    self.stage = Stage::Finished;
                    return Ok(GameActionResult::Finished);
                }
                self.round += 1;
                self.begin_round();
            }
            Stage::Finished => return Err(CoreError::WrongPhase),
        }
        Ok(GameActionResult::Continue)
    }

    fn finish_writing(&mut self) {
        // Promote the latest valid draft of each unconfirmed player at the
        // server deadline. Never overwrite a manually confirmed answer/skip.
        let drafts = std::mem::take(&mut self.drafts);
        for id in &self.players {
            let text = drafts
                .get(id)
                .and_then(|draft| self.validate_response(id, &draft.text).ok());
            let target = if self.stage == Stage::BecauseContinuation {
                &mut self.continuations
            } else {
                &mut self.openings
            };
            target.entry(id.clone()).or_insert(text);
        }
    }

    fn begin_voting(&mut self, rng: &mut impl Rng) {
        self.entries.shuffle(rng);
        for (i, entry) in self.entries.iter_mut().enumerate() {
            entry.id = format!("option-{}", i + 1);
        }
        if self.entries.len() < 2 {
            self.skipped_reason = Some("insufficient_entries".into());
            self.stage = Stage::Reveal;
        } else if !self.players.iter().any(|p| self.can_vote(p)) {
            self.skipped_reason = Some("no_eligible_voters".into());
            self.stage = Stage::Reveal;
        } else {
            self.stage = Stage::Vote;
        }
    }

    fn score_round(&mut self) {
        for entry in &mut self.entries {
            entry.votes = self
                .votes
                .values()
                .filter(|v| v.as_deref() == Some(&entry.id))
                .count() as u32;
            entry.eligible_votes = self
                .votes
                .iter()
                .filter(|(id, vote)| vote.is_some() && !entry.authors.contains(id))
                .count() as u32;
            entry.points_per_author = score(
                &self.settings,
                entry.votes,
                entry.eligible_votes,
                entry.authors.len() == 2,
            );
            for author in &entry.authors {
                *self.scores.get_mut(author).expect("known author") += entry.points_per_author;
                *self.round_points.get_mut(author).expect("known author") +=
                    entry.points_per_author;
            }
        }
    }

    pub fn public(&self) -> Value {
        let plan = &self.plan[self.round];
        let question = match plan {
            RoundPlan::Normal { question } => Some(&question.text),
            _ => None,
        };
        let reveal = matches!(self.stage, Stage::Reveal | Stage::Finished);
        let entries: Vec<Value> = match self.stage {
            Stage::Vote => self
                .entries
                .iter()
                .map(|e| json!({"id": e.id, "text": e.text}))
                .collect(),
            Stage::Reveal | Stage::Finished => self.entries.iter().map(|e| json!(e)).collect(),
            _ => vec![],
        };
        json!({
            "round": self.round + 1, "rounds": self.plan.len(), "stage": self.stage,
            "kind": if question.is_some() { "normal" } else { "special" },
            "question": question, "entries": entries, "score_scale": SCORE_SCALE,
            "scores": self.scores,
            "round_points": if reveal { json!(self.round_points) } else { Value::Null },
            "skipped_reason": if reveal { self.skipped_reason.as_deref() } else { None },
            "submitted": match self.stage {
                Stage::Answer | Stage::BecauseStart => Some(self.openings.len()),
                Stage::BecauseContinuation => Some(self.continuations.len()),
                _ => None,
            },
            "max_chars": self.settings.max_chars
        })
    }

    pub fn private(&self, player: &str) -> Value {
        if !self.scores.contains_key(player) {
            return Value::Null;
        }
        let (acted, own_text) = match self.stage {
            Stage::Answer | Stage::BecauseStart => (
                self.openings.contains_key(player),
                self.openings.get(player).and_then(|v| v.as_deref()),
            ),
            Stage::BecauseContinuation => (
                self.continuations.contains_key(player),
                self.continuations.get(player).and_then(|v| v.as_deref()),
            ),
            Stage::Vote => (self.votes.contains_key(player), None),
            _ => (false, None),
        };
        json!({
            "words": self.words_for(player).map(|p| &p.words),
            "acted": acted, "own_text": own_text,
            "draft": self.drafts.get(player),
            "eligible_entry_ids": if self.stage == Stage::Vote {
                self.eligible_entries(player).iter().map(|e| &e.id).collect::<Vec<_>>()
            } else { vec![] },
            "has_vote_option": self.stage == Stage::Vote && self.can_vote(player),
            "own_vote": if self.stage == Stage::Vote { self.votes.get(player).and_then(|v| v.as_deref()) } else { None },
        })
    }

    pub fn results(&self) -> Value {
        let mut ranking: Vec<_> = self.scores.iter().collect();
        ranking.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let top = ranking.first().map(|(_, points)| **points);
        json!({
            "score_scale": SCORE_SCALE,
            "ranking": ranking.iter().map(|(id, points)| json!({"player_id": id, "points": points})).collect::<Vec<_>>(),
            "winners": ranking.iter().filter(|(_, points)| Some(**points) == top).map(|(id, _)| id).collect::<Vec<_>>(),
        })
    }
}

fn entry(text: String, authors: Vec<String>) -> Entry {
    Entry {
        id: String::new(),
        text,
        authors,
        votes: 0,
        eligible_votes: 0,
        points_per_author: 0,
    }
}

fn strip_connector(text: &str) -> String {
    let result = text.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '.' | '…'));
    if let Some((prefix, last)) = result.rsplit_once(char::is_whitespace) {
        if last.eq_ignore_ascii_case("porque") {
            return prefix.trim_end().to_owned();
        }
    }
    text.to_owned()
}

fn units(value: f64) -> i64 {
    (value * SCORE_SCALE as f64).round() as i64
}
fn rounded_div(numerator: i64, denominator: i64) -> i64 {
    (numerator + denominator / 2) / denominator
}

/// Score in millionths. Eligible voters exclude authors and abstentions.
pub fn score(settings: &Settings, votes: u32, eligible: u32, special: bool) -> i64 {
    if votes == 0 || eligible == 0 {
        return 0;
    }
    let mut points = votes as i64 * units(settings.points_per_vote)
        + rounded_div(
            votes as i64 * units(settings.preference_weight),
            eligible as i64,
        );
    if eligible >= settings.bonus_min_eligible && votes * 100 >= eligible * settings.bonus_threshold
    {
        points += units(settings.preference_bonus);
    }
    if special {
        rounded_div(points * units(settings.special_multiplier), 2 * SCORE_SCALE)
    } else {
        points
    }
}

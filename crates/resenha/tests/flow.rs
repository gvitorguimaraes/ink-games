use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicI64, Ordering},
        Arc, Barrier,
    },
};

use party_core::{CoreError, GameRegistry, Platform, PlatformPhase};
use rand::{rngs::StdRng, SeedableRng};
use resenha::{
    engine::{score, Question, RoundPlan, Stage, State, WordPair},
    module::Resenha,
    Settings, ACTION_ANSWER, ACTION_CONTINUE, ACTION_DRAFT, ACTION_SKIP, ACTION_VOTE, SCORE_SCALE,
};
use serde_json::{json, Value};

fn questions() -> Vec<Question> {
    (0..100)
        .map(|i| Question {
            id: format!("test-question-{i}"),
            text: format!("Qual seria a desculpa mais improvável do robô número {i}?"),
            long: i % 2 == 0,
        })
        .collect()
}

fn pairs() -> Vec<WordPair> {
    (0..16)
        .map(|i| WordPair {
            id: format!("pair-{i}"),
            words: ["abacaxi".into(), format!("robô{i}")],
        })
        .collect()
}

fn players(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("p{i}")).collect()
}

fn state(n: usize, settings: Settings, rng: &mut StdRng) -> State {
    State::start(settings, players(n), questions(), pairs(), rng).unwrap()
}

fn normal() -> Settings {
    Settings {
        rounds: 5,
        special_percent: 0,
        ..Settings::default()
    }
}

#[test]
fn configuration_and_effective_bag() {
    let mut settings = Settings::default();
    assert!(settings.is_valid());
    assert_eq!(settings.special_count(9), 2);
    assert_eq!(settings.special_count(3), 0);
    assert_eq!(settings.max_duration_seconds(9), 1430);
    settings.rounds = 5;
    assert_eq!(settings.special_count(9), 1);
    settings.rounds = 12;
    assert_eq!(settings.special_count(9), 3);
    settings.long_seconds = 15;
    assert!(!settings.is_valid());
    settings.long_seconds = 80;
    settings.special_multiplier = 1.00000001;
    assert!(!settings.is_valid());
    assert!(serde_json::from_value::<Settings>(json!({"unknown": 1})).is_err());
}

#[test]
fn bag_has_exact_count_and_round_questions_are_unique() {
    let mut rng = StdRng::seed_from_u64(42);
    for n in [3, 4, 9, 16] {
        let s = state(n, Settings::default(), &mut rng);
        let unique_questions: std::collections::BTreeSet<_> = s
            .plan
            .iter()
            .filter_map(|p| {
                if let RoundPlan::Normal { question } = p {
                    Some(&question.id)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(s.plan.len(), 10);
        assert_eq!(
            unique_questions.len(),
            10 - s.settings.special_count(n) as usize
        );
        assert_eq!(
            s.plan
                .iter()
                .filter(|p| matches!(p, RoundPlan::Special { .. }))
                .count(),
            s.settings.special_count(n) as usize
        );
    }
}

#[test]
fn simultaneous_vote_anonymous_and_score_only_on_reveal() {
    let mut rng = StdRng::seed_from_u64(12);
    let mut s = state(4, normal(), &mut rng);
    assert_eq!(s.public()["entries"], json!([]));
    assert!(s
        .apply("p0", ACTION_ANSWER, &json!({"text": "  "}), &mut rng)
        .is_err());
    assert!(s
        .apply(
            "p0",
            ACTION_ANSWER,
            &json!({"text": "á".repeat(301)}),
            &mut rng
        )
        .is_err());
    s.apply(
        "p0",
        ACTION_ANSWER,
        &json!({"text": "Resposta secreta"}),
        &mut rng,
    )
    .unwrap();
    assert!(!s.public().to_string().contains("Resposta secreta"));
    assert!(!s.private("p1").to_string().contains("Resposta secreta"));
    assert!(matches!(
        s.apply("p0", ACTION_SKIP, &json!({}), &mut rng),
        Err(CoreError::DuplicateAction)
    ));
    s.apply(
        "p1",
        ACTION_ANSWER,
        &json!({"text": "Outra resposta"}),
        &mut rng,
    )
    .unwrap();
    s.apply("p2", ACTION_SKIP, &json!({}), &mut rng).unwrap();
    s.apply("p3", ACTION_SKIP, &json!({}), &mut rng).unwrap();
    assert_eq!(s.stage, Stage::Vote);
    let hidden = s.public();
    for e in hidden["entries"].as_array().unwrap() {
        assert_eq!(e.as_object().unwrap().len(), 2);
    }
    let a = s
        .entries
        .iter()
        .find(|e| e.authors == ["p0"])
        .unwrap()
        .id
        .clone();
    let b = s
        .entries
        .iter()
        .find(|e| e.authors == ["p1"])
        .unwrap()
        .id
        .clone();
    assert!(matches!(
        s.apply("p0", ACTION_VOTE, &json!({"entry_id": a}), &mut rng),
        Err(CoreError::SelfTarget)
    ));
    s.apply("p0", ACTION_VOTE, &json!({"entry_id": b}), &mut rng)
        .unwrap();
    s.apply("p1", ACTION_VOTE, &json!({"entry_id": a}), &mut rng)
        .unwrap();
    s.apply("p2", ACTION_VOTE, &json!({"entry_id": a}), &mut rng)
        .unwrap();
    assert_eq!(s.scores["p0"], 0);
    assert_eq!(s.public(), hidden);
    s.apply("p3", ACTION_VOTE, &json!({"entry_id": a}), &mut rng)
        .unwrap();
    assert_eq!(s.stage, Stage::Reveal);
    assert_eq!(s.scores["p0"], 5 * SCORE_SCALE);
    assert_eq!(s.scores["p1"], 1_333_333);
    assert!(s.public()["entries"][0]["authors"].is_array());
    assert!(s.public().get("votes").is_none());
    assert!(s.action_ids("p0").is_empty());
}

#[test]
fn insufficient_entries_skip_and_timeout_abstention() {
    let mut rng = StdRng::seed_from_u64(12);
    let mut s = state(4, normal(), &mut rng);
    s.apply("p0", ACTION_ANSWER, &json!({"text":"Resposta"}), &mut rng)
        .unwrap();
    s.advance(&mut rng).unwrap();
    assert_eq!(s.stage, Stage::Reveal);
    assert_eq!(s.skipped_reason.as_deref(), Some("insufficient_entries"));
    assert_eq!(s.openings.len(), 4);
    assert!(s.scores.values().all(|&n| n == 0));
    s.advance(&mut rng).unwrap();
    for p in ["p0", "p1"] {
        s.apply(p, ACTION_ANSWER, &json!({"text": p}), &mut rng)
            .unwrap();
    }
    s.advance(&mut rng).unwrap();
    assert_eq!(s.stage, Stage::Vote);
    let entry = s
        .entries
        .iter()
        .find(|e| e.authors == ["p0"])
        .unwrap()
        .id
        .clone();
    s.apply("p1", ACTION_VOTE, &json!({"entry_id": entry}), &mut rng)
        .unwrap();
    s.advance(&mut rng).unwrap();
    assert_eq!(s.scores["p0"], 2 * SCORE_SCALE); // 1 vote, full preference, no bonus with E=1
    assert_eq!(s.votes.len(), 4);
}

#[test]
fn circle_preserves_odd_and_even_players_and_only_shares_original_words() {
    for n in [4, 9, 16] {
        let mut rng = StdRng::seed_from_u64(n as u64);
        let mut s = state(n, Settings::default(), &mut rng);
        while s.stage != Stage::BecauseStart {
            s.advance(&mut rng).unwrap();
        }
        let ids = s.players.clone();
        let words: std::collections::BTreeMap<_, _> = ids
            .iter()
            .map(|id| (id.clone(), s.private(id)["words"].clone()))
            .collect();
        assert!(s.public().get("words").is_none());
        assert!(s
            .apply(
                &ids[0],
                ACTION_ANSWER,
                &json!({"text": "não contém as palavras"}),
                &mut rng
            )
            .is_err());
        for id in &ids {
            let w = &words[id];
            let phrase = format!(
                "{} encontrou {} porque...",
                w[0].as_str().unwrap(),
                w[1].as_str().unwrap()
            );
            s.apply(id, ACTION_ANSWER, &json!({"text": phrase}), &mut rng)
                .unwrap();
        }
        assert_eq!(s.stage, Stage::BecauseContinuation);
        let mut seen = std::collections::BTreeSet::new();
        for id in &ids {
            let origin = &s.circle[id];
            assert_ne!(id, origin);
            assert!(seen.insert(origin));
            let view = s.private(id);
            assert_eq!(view["words"], words[origin]);
            assert!(view["own_text"].is_null());
            assert!(!view.to_string().contains("encontrou"));
            assert!(view.get("circle").is_none());
        }
        for id in &ids {
            s.apply(
                id,
                ACTION_CONTINUE,
                &json!({"text":"a gravidade tirou férias"}),
                &mut rng,
            )
            .unwrap();
        }
        assert_eq!(s.stage, Stage::Vote);
        assert_eq!(s.entries.len(), n);
        for id in &ids {
            assert_eq!(s.eligible_entries(id).len(), n - 2);
        }
        assert!(s
            .entries
            .iter()
            .all(|e| e.authors.len() == 2 && e.text.matches("porque").count() == 1));
        let entry = s.entries[0].clone();
        for author in &entry.authors {
            assert!(matches!(
                s.apply(
                    author,
                    ACTION_VOTE,
                    &json!({"entry_id": entry.id}),
                    &mut rng
                ),
                Err(CoreError::SelfTarget)
            ));
        }
        for id in ids.iter().filter(|id| !entry.authors.contains(id)) {
            s.apply(id, ACTION_VOTE, &json!({"entry_id": entry.id}), &mut rng)
                .unwrap();
        }
        for author in &entry.authors {
            s.apply(author, ACTION_SKIP, &json!({}), &mut rng).unwrap();
        }
        assert_eq!(s.stage, Stage::Reveal);
        let expected = score(&s.settings, (n - 2) as u32, (n - 2) as u32, true);
        for author in &entry.authors {
            assert_eq!(s.scores[author], expected);
        }
    }
}

#[test]
fn points_are_deterministic_and_ties_are_shared() {
    let settings = Settings::default();
    assert_eq!(score(&settings, 6, 8, false), 7_750_000);
    assert_eq!(score(&settings, 6, 8, true), 4_650_000);
    assert_eq!(score(&settings, 0, 8, false), 0);
    assert_eq!(score(&settings, 2, 2, false), 3_000_000);
    let mut rng = StdRng::seed_from_u64(50);
    let s = state(3, normal(), &mut rng);
    assert_eq!(s.results()["winners"].as_array().unwrap().len(), 3);
}

struct Fixture {
    path: PathBuf,
    clock: Arc<AtomicI64>,
    platform: Arc<Platform>,
    code: String,
    tokens: Vec<String>,
}

fn open(path: &PathBuf, clock: Arc<AtomicI64>) -> Arc<Platform> {
    let mut registry = GameRegistry::new();
    registry.register(Arc::new(Resenha::new(questions(), pairs())));
    Arc::new(
        Platform::open_with_clock(path, registry, move || clock.load(Ordering::SeqCst)).unwrap(),
    )
}

fn fixture() -> Fixture {
    let path = std::env::temp_dir().join(format!(
        "resenha-{}-{}.sqlite",
        std::process::id(),
        rand::random::<u64>()
    ));
    let clock = Arc::new(AtomicI64::new(10_000));
    let platform = open(&path, clock.clone());
    let (host, _) = platform.create_room("resenha").unwrap();
    let mut tokens = vec![host.token];
    for _ in 0..3 {
        tokens.push(platform.join_room(&host.room_code).unwrap().0.token);
    }
    for (i, token) in tokens.iter().enumerate() {
        platform
            .set_nickname(token, &format!("Player {i}"))
            .unwrap();
    }
    platform
        .set_settings(&tokens[0], json!({"rounds":5,"special_percent":0}))
        .unwrap();
    Fixture {
        path,
        clock,
        platform,
        code: host.room_code,
        tokens,
    }
}

impl Fixture {
    fn start(&self) {
        self.platform.start_match(&self.tokens[0]).unwrap();
    }
    fn view(&self) -> party_types::PublicView {
        self.platform.public_view(&self.code).unwrap()
    }
    fn advance(&self) {
        self.clock
            .store(self.view().timer.unwrap().deadline_at_ms, Ordering::SeqCst);
        let batch = self.platform.advance_due().unwrap();
        assert!(batch.errors.is_empty());
        assert_eq!(batch.mutations.len(), 1);
    }
    fn submit(
        &self,
        index: usize,
        action: &str,
        mut payload: Value,
    ) -> Result<party_core::Mutation, CoreError> {
        payload["_phase_id"] = json!(self.view().timer.unwrap().id);
        self.platform
            .submit_action(&self.tokens[index], action, &payload)
    }
}

#[test]
fn platform_concurrent_submissions_reconnect_deadline_and_restart() {
    let f = fixture();
    f.start();
    let timer = f.view().timer.unwrap();
    let original_question = f.view().game_public["question"].clone();
    let barrier = Arc::new(Barrier::new(4));
    let mut threads = vec![];
    for (i, token) in f.tokens.iter().enumerate() {
        let platform = f.platform.clone();
        let token = token.clone();
        let barrier = barrier.clone();
        let phase_id = timer.id.clone();
        threads.push(std::thread::spawn(move || {
            barrier.wait();
            platform
                .submit_action(
                    &token,
                    ACTION_ANSWER,
                    &json!({"text":format!("Resposta {i}"),"_phase_id": phase_id}),
                )
                .unwrap();
        }));
    }
    for thread in threads {
        thread.join().unwrap();
    }
    let voting = f.view();
    assert_eq!(voting.game_public["stage"], "vote");
    assert_eq!(voting.game_public["entries"].as_array().unwrap().len(), 4);
    assert_ne!(voting.timer.as_ref().unwrap().id, timer.id);
    assert!(matches!(
        f.platform.submit_action(
            &f.tokens[0],
            ACTION_ANSWER,
            &json!({"text":"antiga","_phase_id": timer.id})
        ),
        Err(CoreError::StalePhase)
    ));
    let eligible =
        f.platform.player_view(&f.tokens[0]).unwrap().game_private["eligible_entry_ids"].clone();
    f.platform.disconnect(&f.tokens[0]).unwrap();
    let reopened = open(&f.path, f.clock.clone());
    reopened.reconnect(&f.tokens[0]).unwrap();
    let recovered = reopened.player_view(&f.tokens[0]).unwrap();
    assert_eq!(recovered.public.timer, voting.timer);
    assert_eq!(recovered.game_private["eligible_entry_ids"], eligible);
    // One recorded vote, remaining clients time out even when disconnected.
    reopened
        .submit_action(
            &f.tokens[0],
            ACTION_VOTE,
            &json!({
                "_phase_id": recovered.public.timer.unwrap().id, "entry_id": eligible[0]
            }),
        )
        .unwrap();
    f.advance();
    let reveal = f.view();
    assert_eq!(reveal.game_public["stage"], "reveal");
    let points = reveal.game_public["scores"].clone();
    assert_eq!(
        points
            .as_object()
            .unwrap()
            .values()
            .map(|v| v.as_i64().unwrap())
            .sum::<i64>(),
        2 * SCORE_SCALE
    );
    assert!(f.platform.advance_due().unwrap().mutations.is_empty());
    assert_eq!(f.view().game_public["scores"], points);
    f.advance();
    assert_ne!(f.view().game_public["question"], original_question);
    f.platform.end_match(&f.tokens[0]).unwrap();
    assert_eq!(f.view().phase, PlatformPhase::Results);
    assert!(f.view().timer.is_none());
    assert_eq!(f.view().game_public["scores"], points);
    assert!(f
        .platform
        .player_view(&f.tokens[0])
        .unwrap()
        .game_private
        .is_null());
    f.platform.restart_match(&f.tokens[0]).unwrap();
    assert_ne!(f.view().game_public["question"], original_question);
}

#[test]
fn all_rounds_advance_without_host_and_results_clear_deadline() {
    let f = fixture();
    f.start();
    for _ in 0..5 {
        assert_eq!(f.view().game_public["stage"], "answer");
        assert!(matches!(
            f.submit(0, "close_voting", json!({})),
            Err(CoreError::WrongPhase)
        ));
        f.advance(); // nobody answered
        assert_eq!(f.view().game_public["stage"], "reveal");
        f.advance();
    }
    let view = f.view();
    assert_eq!(view.phase, PlatformPhase::Results);
    assert!(view.timer.is_none());
    assert_eq!(
        view.results.unwrap()["winners"].as_array().unwrap().len(),
        4
    );
}

#[test]
fn drafts_stay_private_and_latest_partial_text_is_submitted_at_deadline() {
    let f = fixture();
    f.start();
    let timer = f.view().timer.unwrap();
    f.submit(0, ACTION_DRAFT, json!({"sequence":1,"text":"Primeiro"}))
        .unwrap();
    f.submit(
        0,
        ACTION_DRAFT,
        json!({"sequence":3,"text":"A frase ainda não"}),
    )
    .unwrap();
    // An older HTTP request arrives after the newer version.
    f.submit(
        0,
        ACTION_DRAFT,
        json!({"sequence":2,"text":"Versão antiga"}),
    )
    .unwrap();
    f.submit(
        1,
        ACTION_DRAFT,
        json!({"sequence":1,"text":"Outro rascunho incompleto"}),
    )
    .unwrap();
    f.submit(
        2,
        ACTION_DRAFT,
        json!({"sequence":1,"text":"Vai ser substituído"}),
    )
    .unwrap();
    f.submit(2, ACTION_ANSWER, json!({"text":"Resposta confirmada"}))
        .unwrap();
    assert!(matches!(
        f.submit(
            2,
            ACTION_DRAFT,
            json!({"sequence":2,"text":"Não sobrescrever"})
        ),
        Err(CoreError::DuplicateAction)
    ));
    f.submit(3, ACTION_DRAFT, json!({"sequence":1,"text":"Apagado"}))
        .unwrap();
    f.submit(3, ACTION_DRAFT, json!({"sequence":2,"text":""}))
        .unwrap();
    let current = f.view();
    assert_eq!(current.timer.as_ref(), Some(&timer));
    assert_eq!(current.game_public["submitted"], 1);
    assert_eq!(current.game_public["stage"], "answer");
    assert!(!current
        .game_public
        .to_string()
        .contains("A frase ainda não"));
    assert!(f
        .platform
        .player_view(&f.tokens[1])
        .unwrap()
        .game_private
        .to_string()
        .find("A frase ainda não")
        .is_none());

    // SQLite reopening and reconnect restore the last acknowledged draft.
    f.platform.disconnect(&f.tokens[0]).unwrap();
    let reopened = open(&f.path, f.clock.clone());
    reopened.reconnect(&f.tokens[0]).unwrap();
    let recovered = reopened.player_view(&f.tokens[0]).unwrap();
    assert_eq!(
        recovered.game_private["draft"],
        json!({"sequence":3,"text":"A frase ainda não"})
    );
    assert_eq!(recovered.public.timer, Some(timer.clone()));

    f.clock.store(timer.deadline_at_ms, Ordering::SeqCst);
    assert!(matches!(
        reopened.submit_action(
            &f.tokens[0],
            ACTION_DRAFT,
            &json!({"_phase_id":timer.id,"sequence":4,"text":"Atrasado"})
        ),
        Err(CoreError::DeadlineExpired)
    ));
    let advanced = reopened.advance_due().unwrap();
    assert!(advanced.errors.is_empty());
    assert_eq!(advanced.mutations.len(), 1);
    let voting = f.view();
    assert_eq!(voting.game_public["stage"], "vote");
    let texts: std::collections::BTreeSet<_> = voting.game_public["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        texts,
        [
            "A frase ainda não",
            "Outro rascunho incompleto",
            "Resposta confirmada"
        ]
        .into_iter()
        .collect()
    );
    assert!(reopened.player_view(&f.tokens[0]).unwrap().game_private["draft"].is_null());
    assert!(reopened.advance_due().unwrap().mutations.is_empty());
}

#[test]
fn skip_and_empty_drafts_do_not_compete_and_do_not_advance_early() {
    let mut rng = StdRng::seed_from_u64(83);
    let mut s = state(4, normal(), &mut rng);
    for id in ["p0", "p1", "p2", "p3"] {
        s.apply(
            id,
            ACTION_DRAFT,
            &json!({"sequence":1,"text":"Rascunho"}),
            &mut rng,
        )
        .unwrap();
    }
    assert_eq!(s.stage, Stage::Answer);
    assert_eq!(s.public()["submitted"], 0);
    s.apply("p0", ACTION_SKIP, &json!({}), &mut rng).unwrap();
    s.apply(
        "p1",
        ACTION_DRAFT,
        &json!({"sequence":2,"text":"   "}),
        &mut rng,
    )
    .unwrap();
    assert!(s
        .apply(
            "p1",
            ACTION_DRAFT,
            &json!({"sequence":3,"text":"a".repeat(301)}),
            &mut rng
        )
        .is_err());
    s.advance(&mut rng).unwrap();
    assert_eq!(s.stage, Stage::Vote);
    assert_eq!(s.entries.len(), 2);
    assert!(s.openings["p0"].is_none());
    assert!(s.openings["p1"].is_none());
    assert!(s.drafts.is_empty());
}

#[test]
fn special_writing_autosaves_each_part_without_leaking_to_next_writer() {
    let mut rng = StdRng::seed_from_u64(91);
    let mut s = state(4, Settings::default(), &mut rng);
    while s.stage != Stage::BecauseStart {
        s.advance(&mut rng).unwrap();
    }
    let ids = s.players.clone();
    for (i, id) in ids.iter().enumerate() {
        let words = s.private(id)["words"].as_array().unwrap().clone();
        let text = if i == 0 {
            "Faltaram as palavras".into()
        } else {
            format!(
                "{} {} estava",
                words[0].as_str().unwrap(),
                words[1].as_str().unwrap()
            )
        };
        s.apply(
            id,
            ACTION_DRAFT,
            &json!({"sequence":1,"text":text}),
            &mut rng,
        )
        .unwrap();
    }
    assert_eq!(s.stage, Stage::BecauseStart);
    s.advance(&mut rng).unwrap();
    assert_eq!(s.stage, Stage::BecauseContinuation);
    assert!(s.openings[&ids[0]].is_none());
    assert!(s.drafts.is_empty());
    for id in &ids {
        assert!(s.private(id)["draft"].is_null());
        assert!(s.private(id)["own_text"].is_null());
        s.apply(
            id,
            ACTION_DRAFT,
            &json!({"sequence":1,"text":"a situação era"}),
            &mut rng,
        )
        .unwrap();
    }
    s.advance(&mut rng).unwrap();
    assert_eq!(s.stage, Stage::Vote);
    assert_eq!(s.entries.len(), 3);
    assert!(s
        .entries
        .iter()
        .all(|e| e.text.ends_with(" porque a situação era")));
    assert!(s.drafts.is_empty());
}

#[test]
fn old_persisted_states_can_be_read_without_drafts() {
    let mut rng = StdRng::seed_from_u64(29);
    let mut saved = serde_json::to_value(state(3, normal(), &mut rng)).unwrap();
    saved.as_object_mut().unwrap().remove("drafts");
    let restored: State = serde_json::from_value(saved).unwrap();
    assert!(restored.drafts.is_empty());
}

use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Barrier};

use party_core::{
    AvailableAction, CoreError, GameActionContext, GameActionResult, GameInfo, GameModule,
    GameRegistry, MatchEndContext, PhaseTimer, Platform, PlatformPhase, StartContext,
    TimeoutContext,
};
use serde_json::{json, Value};

struct TimedGame;

impl GameModule for TimedGame {
    fn info(&self) -> GameInfo {
        GameInfo {
            id: "timed".into(),
            name: "Timed".into(),
            path: "timed".into(),
            min_players: 2,
            max_players: 8,
        }
    }

    fn validate_settings(&self, settings: &Value) -> Result<(), CoreError> {
        if settings["invalid"] == true {
            Err(CoreError::InvalidSettings)
        } else {
            Ok(())
        }
    }

    fn default_settings(&self) -> Value {
        json!({"fail_timeout": false, "duration": 1000})
    }

    fn start(&self, ctx: StartContext<'_>) -> Result<Value, CoreError> {
        ctx.database
            .execute_batch("CREATE TABLE IF NOT EXISTS timer_audit (room_id TEXT, event TEXT)")?;
        Ok(
            json!({"stage": 0, "submissions": 0, "timeouts": 0, "fail_timeout": ctx.settings["fail_timeout"] == true}),
        )
    }

    fn phase_timer(&self, state: &Value) -> Option<PhaseTimer> {
        let stage = state["stage"].as_u64()?;
        Some(PhaseTimer {
            key: format!("stage:{stage}"),
            duration_ms: if stage == 0 { 1000 } else { 2000 },
        })
    }

    fn handle_action(&self, mut ctx: GameActionContext<'_>) -> Result<GameActionResult, CoreError> {
        if ctx.action_id != "submit" {
            return Err(CoreError::WrongPhase);
        }
        let stage = ctx.match_state["stage"].as_u64().unwrap();
        ctx.consume_once(&format!("submit:{stage}"))?;
        ctx.database.execute(
            "INSERT INTO timer_audit VALUES (?1, 'submit')",
            [&ctx.players[0].room_id],
        )?;
        if ctx.payload["reject"] == true {
            return Err(CoreError::Game("rejected".into()));
        }
        let count = ctx.match_state["submissions"].as_u64().unwrap() + 1;
        if count as usize == ctx.players.len() {
            if stage == 1 {
                return Ok(GameActionResult::Finished);
            }
            ctx.match_state["stage"] = json!(stage + 1);
            ctx.match_state["submissions"] = json!(0);
        } else {
            ctx.match_state["submissions"] = json!(count);
        }
        Ok(GameActionResult::Continue)
    }

    fn on_timeout(&self, ctx: TimeoutContext<'_>) -> Result<GameActionResult, CoreError> {
        let stage = ctx.match_state["stage"].as_u64().unwrap();
        assert_eq!(ctx.phase_key, format!("stage:{stage}"));
        ctx.database.execute(
            "INSERT INTO timer_audit VALUES (?1, 'timeout')",
            [ctx.room_id],
        )?;
        if ctx.match_state["fail_timeout"] == true {
            return Err(CoreError::Game("timeout failed".into()));
        }
        let timeouts = ctx.match_state["timeouts"].as_u64().unwrap() + 1;
        ctx.match_state["timeouts"] = json!(timeouts);
        if stage == 1 {
            return Ok(GameActionResult::Finished);
        }
        ctx.match_state["stage"] = json!(1);
        ctx.match_state["submissions"] = json!(0);
        Ok(GameActionResult::Continue)
    }

    fn on_match_end(&self, ctx: MatchEndContext<'_>) -> Result<(), CoreError> {
        ctx.database.execute(
            "INSERT INTO timer_audit VALUES (?1, 'finish')",
            [ctx.room_id],
        )?;
        Ok(())
    }

    fn public_state(&self, state: &Value, _: &PlatformPhase) -> Value {
        state.clone()
    }
    fn player_state(&self, _: &Value, _: &str, _: &PlatformPhase) -> Value {
        Value::Null
    }
    fn available_actions(&self, _: &Value, _: &str, _: &PlatformPhase) -> Vec<AvailableAction> {
        vec![]
    }
    fn results(&self, state: &Value) -> Value {
        state.clone()
    }
}

struct Fixture {
    path: PathBuf,
    clock: Arc<AtomicI64>,
    platform: Platform,
    code: String,
    host: String,
    guest: String,
}

fn open(path: &PathBuf, clock: Arc<AtomicI64>) -> Platform {
    let mut games = GameRegistry::new();
    games.register(Arc::new(TimedGame));
    Platform::open_with_clock(path, games, move || clock.load(Ordering::SeqCst)).unwrap()
}

fn fixture() -> Fixture {
    let path = std::env::temp_dir().join(format!("party-timer-{}.sqlite", uuid::Uuid::new_v4()));
    let clock = Arc::new(AtomicI64::new(10_000));
    let platform = open(&path, clock.clone());
    let (host, _) = platform.create_room("timed").unwrap();
    let (guest, _) = platform.join_room(&host.room_code).unwrap();
    platform.set_nickname(&host.token, "Host").unwrap();
    platform.set_nickname(&guest.token, "Guest").unwrap();
    Fixture {
        path,
        clock,
        platform,
        code: host.room_code,
        host: host.token,
        guest: guest.token,
    }
}

fn audit_count(path: &PathBuf, event: &str) -> i64 {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.query_row(
        "SELECT COUNT(*) FROM timer_audit WHERE event = ?1",
        [event],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn deadline_persists_and_does_not_reset_on_submissions_or_reconnect() {
    let f = fixture();
    let initial = f.platform.start_match(&f.host).unwrap().public;
    let timer = initial.timer.unwrap();
    assert_eq!(timer.deadline_at_ms, 11_000);
    assert_eq!(initial.server_now_ms, 10_000);
    f.clock.store(10_500, Ordering::SeqCst);
    let submitted = f
        .platform
        .submit_action(&f.host, "submit", &json!({"_phase_id": timer.id}))
        .unwrap();
    assert_eq!(submitted.public.timer.as_ref(), Some(&timer));
    f.platform.disconnect(&f.guest).unwrap();
    assert_eq!(
        f.platform
            .reconnect(&f.guest)
            .unwrap()
            .public
            .timer
            .as_ref(),
        Some(&timer)
    );
    assert!(f.platform.advance_due().unwrap().mutations.is_empty());
    let other = open(&f.path, f.clock.clone());
    assert_eq!(
        other.public_view(&f.code).unwrap().timer.as_ref(),
        Some(&timer)
    );
    f.clock.store(11_000, Ordering::SeqCst);
    assert!(matches!(
        other.submit_action(&f.guest, "submit", &json!({"_phase_id": timer.id})),
        Err(CoreError::DeadlineExpired)
    ));
    let batch = other.advance_due().unwrap();
    assert!(batch.errors.is_empty());
    assert_eq!(batch.mutations.len(), 1);
    let next = batch.mutations[0].public.timer.as_ref().unwrap();
    assert_ne!(next.id, timer.id);
    assert_eq!(next.deadline_at_ms, 13_000);
    assert!(matches!(
        other.submit_action(&f.guest, "submit", &json!({"_phase_id": timer.id})),
        Err(CoreError::StalePhase)
    ));
    assert!(other.advance_due().unwrap().mutations.is_empty());
    f.clock.store(13_000, Ordering::SeqCst);
    let done = other.advance_due().unwrap();
    assert_eq!(done.mutations[0].public.phase, PlatformPhase::Results);
    assert!(done.mutations[0].public.timer.is_none());
    assert_eq!(audit_count(&f.path, "timeout"), 2);
    assert_eq!(audit_count(&f.path, "finish"), 1);
    assert!(f.platform.advance_due().unwrap().mutations.is_empty());
    let restarted = f
        .platform
        .restart_match(&f.host)
        .unwrap()
        .public
        .timer
        .unwrap();
    assert_ne!(restarted.id, timer.id);
    assert_ne!(restarted.id, next.id);
}

#[test]
fn rejected_action_rolls_back_module_writes_and_consumed_key() {
    let f = fixture();
    let initial = f.platform.start_match(&f.host).unwrap().public;
    let timer = initial.timer.unwrap();
    assert!(f
        .platform
        .submit_action(
            &f.host,
            "submit",
            &json!({"_phase_id": timer.id, "reject": true})
        )
        .is_err());
    assert_eq!(audit_count(&f.path, "submit"), 0);
    assert_eq!(
        f.platform.public_view(&f.code).unwrap().revision,
        initial.revision
    );
    f.platform
        .submit_action(&f.host, "submit", &json!({"_phase_id": timer.id}))
        .unwrap();
    assert_eq!(audit_count(&f.path, "submit"), 1);
}

#[test]
fn final_submission_advances_early_and_old_timer_cannot_fire() {
    let f = fixture();
    let timer = f
        .platform
        .start_match(&f.host)
        .unwrap()
        .public
        .timer
        .unwrap();
    assert!(matches!(
        f.platform.submit_action(&f.host, "submit", &json!({})),
        Err(CoreError::StalePhase)
    ));
    f.clock.store(10_200, Ordering::SeqCst);
    f.platform
        .submit_action(&f.host, "submit", &json!({"_phase_id": timer.id}))
        .unwrap();
    let next = f
        .platform
        .submit_action(&f.guest, "submit", &json!({"_phase_id": timer.id}))
        .unwrap()
        .public
        .timer
        .unwrap();
    assert_ne!(next.id, timer.id);
    assert_eq!(next.deadline_at_ms, 12_200);
    f.clock.store(11_000, Ordering::SeqCst);
    assert!(f.platform.advance_due().unwrap().mutations.is_empty());
    f.platform.end_match(&f.host).unwrap();
    f.clock.store(20_000, Ordering::SeqCst);
    assert!(f.platform.advance_due().unwrap().mutations.is_empty());
    assert_eq!(audit_count(&f.path, "timeout"), 0);
}

#[test]
fn simultaneous_workers_only_advance_a_due_phase_once() {
    let f = fixture();
    f.platform.start_match(&f.host).unwrap();
    f.clock.store(11_000, Ordering::SeqCst);
    let other = open(&f.path, f.clock.clone());
    let gate = Barrier::new(2);
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            gate.wait();
            f.platform.advance_due().unwrap()
        });
        let b = scope.spawn(|| {
            gate.wait();
            other.advance_due().unwrap()
        });
        (a.join().unwrap(), b.join().unwrap())
    });
    assert_eq!(a.mutations.len() + b.mutations.len(), 1);
    assert!(a.errors.is_empty() && b.errors.is_empty());
    assert_eq!(audit_count(&f.path, "timeout"), 1);
}

#[test]
fn simultaneous_deadline_and_late_submission_cannot_cross_phase() {
    let f = fixture();
    let timer = f
        .platform
        .start_match(&f.host)
        .unwrap()
        .public
        .timer
        .unwrap();
    f.clock.store(timer.deadline_at_ms, Ordering::SeqCst);
    let other = open(&f.path, f.clock.clone());
    let gate = Barrier::new(2);
    let (action, batch) = std::thread::scope(|scope| {
        let action = scope.spawn(|| {
            gate.wait();
            f.platform
                .submit_action(&f.host, "submit", &json!({"_phase_id": timer.id}))
        });
        let worker = scope.spawn(|| {
            gate.wait();
            other.advance_due().unwrap()
        });
        (action.join().unwrap(), worker.join().unwrap())
    });
    assert!(matches!(
        action,
        Err(CoreError::DeadlineExpired | CoreError::StalePhase)
    ));
    assert_eq!(batch.mutations.len(), 1);
    assert_eq!(audit_count(&f.path, "submit"), 0);
    assert_eq!(audit_count(&f.path, "timeout"), 1);
}

#[test]
fn failed_timeout_rolls_back_and_does_not_block_other_rooms() {
    let f = fixture();
    assert!(matches!(
        f.platform.set_settings(&f.host, json!({"invalid":true})),
        Err(CoreError::InvalidSettings)
    ));
    f.platform
        .set_settings(&f.host, json!({"fail_timeout": true}))
        .unwrap();
    let first = f.platform.start_match(&f.host).unwrap().public;
    let (host, _) = f.platform.create_room("timed").unwrap();
    let (guest, _) = f.platform.join_room(&host.room_code).unwrap();
    f.platform.set_nickname(&host.token, "Other host").unwrap();
    f.platform
        .set_nickname(&guest.token, "Other guest")
        .unwrap();
    f.platform.start_match(&host.token).unwrap();
    f.clock.store(11_000, Ordering::SeqCst);
    let batch = f.platform.advance_due().unwrap();
    assert_eq!(batch.errors.len(), 1);
    assert_eq!(batch.mutations.len(), 1);
    assert_eq!(batch.mutations[0].public.room_code, host.room_code);
    assert_eq!(audit_count(&f.path, "timeout"), 1);
    assert_eq!(f.platform.public_view(&f.code).unwrap().timer, first.timer);
    assert_eq!(
        f.platform.public_view(&f.code).unwrap().revision,
        first.revision
    );
}

#[test]
fn old_rooms_schema_migrates_without_losing_existing_rooms() {
    let path = std::env::temp_dir().join(format!("party-old-{}.sqlite", uuid::Uuid::new_v4()));
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE rooms (id TEXT PRIMARY KEY, code TEXT UNIQUE NOT NULL, game_id TEXT NOT NULL, phase TEXT NOT NULL, match_state TEXT NOT NULL, created_at INTEGER NOT NULL); INSERT INTO rooms VALUES ('old', 'OLD123', 'timed', 'lobby', 'null', 1);").unwrap();
    drop(conn);
    let p = open(&path, Arc::new(AtomicI64::new(42)));
    let view = p.public_view("OLD123").unwrap();
    assert_eq!(view.phase, PlatformPhase::Lobby);
    assert_eq!(view.settings, json!({}));
    assert_eq!(view.revision, 0);
    assert!(view.timer.is_none());
}

#[test]
fn module_defaults_are_present_and_partial_settings_are_validated() {
    let f = fixture();
    let view = f.platform.public_view(&f.code).unwrap();
    assert_eq!(
        view.settings,
        json!({"fail_timeout": false, "duration": 1000})
    );
    let updated = f
        .platform
        .set_settings(&f.host, json!({"duration": 2000}))
        .unwrap();
    assert_eq!(
        updated.public.settings,
        json!({"fail_timeout": false, "duration": 2000})
    );
    assert!(matches!(
        f.platform.set_settings(&f.host, json!({"invalid": true})),
        Err(CoreError::InvalidSettings)
    ));
    assert_eq!(
        f.platform.public_view(&f.code).unwrap().settings,
        updated.public.settings
    );
}

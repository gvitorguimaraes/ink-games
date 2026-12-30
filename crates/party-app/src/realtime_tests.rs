use std::sync::{
    atomic::{AtomicI64, Ordering},
    Arc,
};
use std::time::Duration;

use crate::hub::Hub;
use crate::realtime::spawn_deadline_worker;
use party_core::{
    AvailableAction, CoreError, GameActionContext, GameActionResult, GameInfo, GameModule,
    GameRegistry, PhaseTimer, Platform, PlatformPhase, StartContext, TimeoutContext,
};
use serde_json::{json, Value};

struct TestGame;
impl GameModule for TestGame {
    fn info(&self) -> GameInfo {
        GameInfo {
            id: "test".into(),
            name: "Test".into(),
            path: "test".into(),
            min_players: 1,
            max_players: 4,
        }
    }
    fn start(&self, _: StartContext<'_>) -> Result<Value, CoreError> {
        Ok(json!({"finished": false}))
    }
    fn phase_timer(&self, _: &Value) -> Option<PhaseTimer> {
        Some(PhaseTimer {
            key: "play".into(),
            duration_ms: 1000,
        })
    }
    fn on_timeout(&self, ctx: TimeoutContext<'_>) -> Result<GameActionResult, CoreError> {
        ctx.match_state["finished"] = json!(true);
        Ok(GameActionResult::Finished)
    }
    fn handle_action(&self, _: GameActionContext<'_>) -> Result<GameActionResult, CoreError> {
        Err(CoreError::WrongPhase)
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

fn fixture() -> (Arc<Platform>, Arc<Hub>, Arc<AtomicI64>) {
    let id = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let path = std::env::temp_dir().join(format!("party-realtime-{id}.sqlite"));
    let clock = Arc::new(AtomicI64::new(1000));
    let now = clock.clone();
    let mut games = GameRegistry::new();
    games.register(Arc::new(TestGame));
    let platform =
        Platform::open_with_clock(&path, games, move || now.load(Ordering::SeqCst)).unwrap();
    (Arc::new(platform), Arc::new(Hub::new()), clock)
}

#[test]
fn newer_snapshot_is_not_overwritten_by_delayed_publish() {
    let (p, hub, _) = fixture();
    let (room, initial) = p.create_room("test").unwrap();
    let rx = hub.subscribe_screen(room.room_code);
    let newer = p.set_nickname(&room.token, "Host").unwrap();
    hub.publish(&newer);
    hub.publish(&initial);
    assert_eq!(
        rx.borrow().as_ref().unwrap().revision,
        newer.public.revision
    );
}

#[test]
fn old_socket_disconnect_does_not_disconnect_second_socket() {
    let (p, hub, _) = fixture();
    let (room, _) = p.create_room("test").unwrap();
    let (_, first) = hub.connect_player(&p, &room.token).unwrap();
    let (_, second) = hub.connect_player(&p, &room.token).unwrap();
    drop(first);
    hub.disconnect_player(&p, &room.token).unwrap();
    assert!(p.public_view(&room.room_code).unwrap().players[0].connected);
    drop(second);
    hub.disconnect_player(&p, &room.token).unwrap();
    assert!(!p.public_view(&room.room_code).unwrap().players[0].connected);
}

#[tokio::test]
async fn scheduler_finishes_expired_room_without_player_requests_and_publishes() {
    let (p, hub, clock) = fixture();
    let (room, _) = p.create_room("test").unwrap();
    p.set_nickname(&room.token, "Host").unwrap();
    p.start_match(&room.token).unwrap();
    // No player sockets or actions: only a passive observer of the hub.
    let mut rx = hub.subscribe_screen(room.room_code.clone());
    clock.store(2000, Ordering::SeqCst);
    let worker = spawn_deadline_worker(p.clone(), hub.clone());
    tokio::time::timeout(Duration::from_secs(5), rx.changed())
        .await
        .unwrap()
        .unwrap();
    let view = rx.borrow().clone().unwrap();
    assert_eq!(view.phase, PlatformPhase::Results);
    assert!(view.timer.is_none());
    assert_eq!(view.results.unwrap()["finished"], true);
    worker.abort();
    assert_eq!(
        p.public_view(&room.room_code).unwrap().phase,
        PlatformPhase::Results
    );
}

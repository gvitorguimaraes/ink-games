use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use party_core::{
    AvailableAction, CoreError, GameActionContext, GameActionResult, GameInfo, GameModule,
    GameRegistry, Platform, PlatformPhase, StartContext,
};
use serde_json::{json, Value};

static DB_SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_db() -> PathBuf {
    let n = DB_SEQ.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("party-core-{}-{n}.sqlite", std::process::id()))
}

struct SecretVoteGame;

impl GameModule for SecretVoteGame {
    fn info(&self) -> GameInfo {
        GameInfo {
            id: "secret-vote".into(),
            name: "Secret Vote".into(),
            path: "secret-vote".into(),
            min_players: 2,
            max_players: 8,
        }
    }

    fn start(&self, ctx: StartContext<'_>) -> Result<Value, CoreError> {
        let mut secrets = serde_json::Map::new();
        for player in ctx.players {
            secrets.insert(player.id.clone(), json!(format!("role-{}", player.id)));
        }
        Ok(json!({
            "secrets": secrets,
            "votes": {},
            "revealed": false
        }))
    }

    fn handle_action(&self, mut ctx: GameActionContext<'_>) -> Result<GameActionResult, CoreError> {
        if ctx.action_id != "vote" {
            return Err(CoreError::Game("ação desconhecida".into()));
        }
        ctx.consume_once("vote")?;
        let target = ctx
            .payload
            .get("target_id")
            .and_then(Value::as_str)
            .ok_or_else(|| CoreError::Game("alvo obrigatório".into()))?;
        if target == ctx.player_id {
            return Err(CoreError::SelfTarget);
        }
        if !ctx.players.iter().any(|p| p.id == target) {
            return Err(CoreError::Game("alvo inválido".into()));
        }
        ctx.match_state
            .get_mut("votes")
            .and_then(Value::as_object_mut)
            .ok_or_else(|| CoreError::Game("estado inválido".into()))?
            .insert(ctx.player_id.to_string(), json!(target));
        let votes = ctx.match_state["votes"]
            .as_object()
            .map(|o| o.len())
            .unwrap_or(0);
        if votes >= ctx.players.len() {
            ctx.match_state["revealed"] = json!(true);
            return Ok(GameActionResult::Finished);
        }
        Ok(GameActionResult::Continue)
    }

    fn public_state(&self, match_state: &Value, _phase: &PlatformPhase) -> Value {
        let revealed = match_state
            .get("revealed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if revealed {
            json!({
                "revealed": true,
                "tally": match_state.get("votes").cloned().unwrap_or(json!({}))
            })
        } else {
            json!({
                "revealed": false,
                "vote_count": match_state.get("votes").and_then(Value::as_object).map(|o| o.len()).unwrap_or(0)
            })
        }
    }

    fn player_state(&self, match_state: &Value, player_id: &str, _phase: &PlatformPhase) -> Value {
        json!({
            "secret": match_state.pointer(&format!("/secrets/{player_id}")).cloned().unwrap_or(Value::Null)
        })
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
        let voted = match_state
            .get("votes")
            .and_then(Value::as_object)
            .is_some_and(|o| o.contains_key(player_id));
        if voted {
            vec![]
        } else {
            vec![AvailableAction {
                id: "vote".into(),
                label: "Votar".into(),
            }]
        }
    }

    fn results(&self, match_state: &Value) -> Value {
        json!({ "votes": match_state.get("votes").cloned().unwrap_or(json!({})) })
    }
}

fn platform() -> (Platform, PathBuf) {
    let path = temp_db();
    let mut games = GameRegistry::new();
    games.register(Arc::new(SecretVoteGame));
    (Platform::open(&path, games).unwrap(), path)
}

fn reopen(path: &PathBuf) -> Platform {
    let mut games = GameRegistry::new();
    games.register(Arc::new(SecretVoteGame));
    Platform::open(path, games).unwrap()
}

fn two_players() -> (Platform, String, String, String) {
    let (p, _) = platform();
    let (created, _) = p.create_room("secret-vote").unwrap();
    let (joined, _) = p.join_room(&created.room_code).unwrap();
    p.set_nickname(&created.token, "Host").unwrap();
    p.set_nickname(&joined.token, "Guest").unwrap();
    (p, created.room_code, created.token, joined.token)
}

#[test]
fn create_room_makes_host() {
    let (p, _) = platform();
    let (created, mutation) = p.create_room("secret-vote").unwrap();
    assert_eq!(created.room_code.len(), 3);
    assert!(created
        .room_code
        .chars()
        .all(|c| c.is_ascii_uppercase() && c != 'I' && c != 'O'));
    assert!(created.room_code.chars().all(|c| !c.is_ascii_digit()));
    assert_eq!(mutation.public.phase, PlatformPhase::Lobby);
    assert_eq!(mutation.public.players.len(), 1);
    assert!(mutation.public.players[0].is_host);
}

#[test]
fn unknown_game_is_rejected() {
    let (p, _) = platform();
    let err = p.create_room("nao-existe").unwrap_err();
    assert!(matches!(err, CoreError::UnknownGame));
}

#[test]
fn join_by_code_and_nickname() {
    let (p, _) = platform();
    let (created, _) = p.create_room("secret-vote").unwrap();
    let (joined, _) = p.join_room(&created.room_code.to_lowercase()).unwrap();
    p.set_nickname(&joined.token, "Ana").unwrap();
    let view = p.player_view(&joined.token).unwrap();
    assert_eq!(view.nickname.as_deref(), Some("Ana"));
    assert!(!view.is_host);
}

#[test]
fn cannot_join_after_start() {
    let (p, code, host, _) = two_players();
    p.start_match(&host).unwrap();
    let err = p.join_room(&code).unwrap_err();
    assert!(matches!(err, CoreError::JoinNotAllowed));
}

#[test]
fn start_requires_min_players_and_nicknames() {
    let (p, _) = platform();
    let (created, _) = p.create_room("secret-vote").unwrap();
    p.set_nickname(&created.token, "Só").unwrap();
    let err = p.start_match(&created.token).unwrap_err();
    assert!(matches!(err, CoreError::TooFewPlayers));
}

#[test]
fn guest_cannot_start() {
    let (p, _, _, guest) = two_players();
    let err = p.start_match(&guest).unwrap_err();
    assert!(matches!(err, CoreError::NotHost));
}

#[test]
fn public_view_hides_secrets_and_player_view_shows_them() {
    let (p, code, host, guest) = two_players();
    p.start_match(&host).unwrap();
    let public = p.public_view(&code).unwrap();
    let encoded = serde_json::to_string(&public).unwrap();
    assert!(!encoded.contains("role-"));
    assert!(!encoded.contains("secrets"));
    let host_view = p.player_view(&host).unwrap();
    let guest_view = p.player_view(&guest).unwrap();
    assert_ne!(host_view.game_private, guest_view.game_private);
    assert!(host_view.game_private.get("secret").is_some());
    assert!(host_view.available_actions.iter().any(|a| a.id == "vote"));
}

#[test]
fn duplicate_vote_is_rejected() {
    let (p, _, host, guest) = two_players();
    p.start_match(&host).unwrap();
    let host_id = p.player_view(&host).unwrap().player_id;
    p.submit_action(&guest, "vote", &json!({ "target_id": host_id }))
        .unwrap();
    let err = p
        .submit_action(&guest, "vote", &json!({ "target_id": host_id }))
        .unwrap_err();
    assert!(matches!(err, CoreError::DuplicateAction));
}

#[test]
fn rejected_vote_does_not_consume_confirmation_or_revision() {
    let (p, code, host, guest) = two_players();
    p.start_match(&host).unwrap();
    let host_id = p.player_view(&host).unwrap().player_id;
    let guest_id = p.player_view(&guest).unwrap().player_id;
    let before = p.public_view(&code).unwrap();
    // The mock game consumes "vote" before validating the target.
    assert!(matches!(
        p.submit_action(&guest, "vote", &json!({"target_id": guest_id})),
        Err(CoreError::SelfTarget)
    ));
    assert_eq!(p.public_view(&code).unwrap().revision, before.revision);
    let accepted = p
        .submit_action(&guest, "vote", &json!({"target_id": host_id}))
        .unwrap();
    assert_eq!(accepted.public.revision, before.revision + 1);
    assert_eq!(accepted.public.game_public["vote_count"], 1);
}

#[test]
fn simultaneous_votes_on_two_connections_are_not_lost() {
    let (p, path) = platform();
    let (host, _) = p.create_room("secret-vote").unwrap();
    let (guest, _) = p.join_room(&host.room_code).unwrap();
    p.set_nickname(&host.token, "Host").unwrap();
    p.set_nickname(&guest.token, "Guest").unwrap();
    p.start_match(&host.token).unwrap();
    let host_id = p.player_view(&host.token).unwrap().player_id;
    let guest_id = p.player_view(&guest.token).unwrap().player_id;
    let before = p.public_view(&host.room_code).unwrap().revision;
    let second = reopen(&path);
    let barrier = Arc::new(std::sync::Barrier::new(2));
    let (first, other) = std::thread::scope(|scope| {
        let b = barrier.clone();
        let a = scope.spawn(|| {
            barrier.wait();
            p.submit_action(&host.token, "vote", &json!({"target_id": guest_id}))
                .unwrap()
        });
        let c = scope.spawn(move || {
            b.wait();
            second
                .submit_action(&guest.token, "vote", &json!({"target_id": host_id}))
                .unwrap()
        });
        (a.join().unwrap(), c.join().unwrap())
    });
    assert_ne!(first.public.revision, other.public.revision);
    let final_view = p.public_view(&host.room_code).unwrap();
    assert_eq!(final_view.phase, PlatformPhase::Results);
    assert_eq!(final_view.revision, before + 2);
    assert_eq!(
        final_view.results.unwrap()["votes"]
            .as_object()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn cannot_vote_in_lobby() {
    let (p, _, host, guest) = two_players();
    let err = p
        .submit_action(&guest, "vote", &json!({ "target_id": "x" }))
        .unwrap_err();
    assert!(matches!(err, CoreError::WrongPhase));
    let _ = host;
}

#[test]
fn match_finishes_when_all_vote_then_host_can_restart_or_close() {
    let (p, code, host, guest) = two_players();
    p.start_match(&host).unwrap();
    let host_id = p.player_view(&host).unwrap().player_id;
    let guest_id = p.player_view(&guest).unwrap().player_id;
    p.submit_action(&host, "vote", &json!({ "target_id": guest_id }))
        .unwrap();
    let mutation = p
        .submit_action(&guest, "vote", &json!({ "target_id": host_id }))
        .unwrap();
    assert_eq!(mutation.public.phase, PlatformPhase::Results);
    assert!(mutation.public.results.is_some());
    let restarted = p.restart_match(&host).unwrap();
    assert_eq!(restarted.public.phase, PlatformPhase::Playing);
    let closed = p.close_room(&host).unwrap();
    assert_eq!(closed.public.phase, PlatformPhase::Closed);
    let err = p.public_view(&code);
    assert!(err.is_ok());
}

#[test]
fn disconnect_and_reconnect_keep_progress() {
    let (p, _, host, guest) = two_players();
    p.start_match(&host).unwrap();
    let host_id = p.player_view(&host).unwrap().player_id;
    p.submit_action(&guest, "vote", &json!({ "target_id": host_id }))
        .unwrap();
    p.disconnect(&guest).unwrap();
    let after = p.reconnect(&guest).unwrap();
    let guest_view = after
        .player_views
        .iter()
        .find(|(token, _)| token == &guest)
        .unwrap();
    assert!(guest_view
        .1
        .public
        .players
        .iter()
        .any(|pl| !pl.connected || pl.id == host_id));
    assert!(guest_view.1.game_private.get("secret").is_some());
    assert!(!guest_view
        .1
        .available_actions
        .iter()
        .any(|a| a.id == "vote"));
}

#[test]
fn sqlite_survives_process_reopen() {
    let path = temp_db();
    let token;
    let code;
    {
        let mut games = GameRegistry::new();
        games.register(Arc::new(SecretVoteGame));
        let p = Platform::open(&path, games).unwrap();
        let (created, _) = p.create_room("secret-vote").unwrap();
        p.set_nickname(&created.token, "Host").unwrap();
        token = created.token;
        code = created.room_code;
    }
    let p = reopen(&path);
    let view = p.player_view(&token).unwrap();
    assert_eq!(view.public.room_code, code);
    assert_eq!(view.nickname.as_deref(), Some("Host"));
    assert_eq!(view.public.phase, PlatformPhase::Lobby);
}

#[test]
fn registry_lists_only_registered_modules() {
    let (p, _) = platform();
    let games = p.list_games();
    assert_eq!(games.len(), 1);
    assert_eq!(games[0].id, "secret-vote");
}

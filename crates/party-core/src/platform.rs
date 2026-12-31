use std::path::Path;

use party_types::{
    AvailableAction, CreateRoomResponse, GameInfo, JoinRoomResponse, PlatformPhase, PlayerPublic,
    PlayerView, PublicView,
};
use rand::Rng;
use serde_json::Value;
use uuid::Uuid;

use crate::error::CoreError;
use crate::game::{make_action_context, GameActionResult, GameRegistry};
use crate::model::{Mutation, Player, Room};
use crate::store::SqliteStore;

const PLATFORM_START: &str = "platform:start";
const PLATFORM_END: &str = "platform:end";
const PLATFORM_RESTART: &str = "platform:restart";
const PLATFORM_CLOSE: &str = "platform:close";
const PLATFORM_NICKNAME: &str = "platform:nickname";
const PLATFORM_SETTINGS: &str = "platform:settings";

pub struct Platform {
    store: SqliteStore,
    games: GameRegistry,
}

impl Platform {
    pub fn open(database_path: &Path, games: GameRegistry) -> Result<Self, CoreError> {
        Ok(Self {
            store: SqliteStore::open(database_path)?,
            games,
        })
    }

    pub fn list_games(&self) -> Vec<GameInfo> {
        self.games.list()
    }

    pub fn create_room(&self, game_id: &str) -> Result<(CreateRoomResponse, Mutation), CoreError> {
        let game = self.games.get(game_id)?;
        let info = game.info();
        let room_id = Uuid::new_v4().to_string();
        let player_id = Uuid::new_v4().to_string();
        let token = Uuid::new_v4().to_string();
        let code = self.unique_code()?;
        let room = Room {
            id: room_id.clone(),
            code: code.clone(),
            game_id: info.id,
            phase: PlatformPhase::Lobby,
            match_state: Value::Null,
            settings: serde_json::json!({}),
        };
        self.store.insert_room(&room)?;
        self.store.insert_player(&Player {
            id: player_id,
            room_id,
            token: token.clone(),
            nickname: None,
            is_host: true,
            connected: true,
        })?;
        let mutation = self.mutation(&code)?;
        Ok((
            CreateRoomResponse {
                room_code: code,
                token,
            },
            mutation,
        ))
    }

    pub fn join_room(&self, code: &str) -> Result<(JoinRoomResponse, Mutation), CoreError> {
        let room = self.store.room_by_code(&code.to_uppercase())?;
        if room.phase == PlatformPhase::Closed {
            return Err(CoreError::RoomClosed);
        }
        if room.phase != PlatformPhase::Lobby {
            return Err(CoreError::JoinNotAllowed);
        }
        let game = self.games.get(&room.game_id)?;
        let info = game.info();
        let players = self.store.players_in_room(&room.id)?;
        if players.len() as u32 >= info.max_players {
            return Err(CoreError::TooManyPlayers);
        }
        let token = Uuid::new_v4().to_string();
        self.store.insert_player(&Player {
            id: Uuid::new_v4().to_string(),
            room_id: room.id,
            token: token.clone(),
            nickname: None,
            is_host: false,
            connected: true,
        })?;
        let mutation = self.mutation(&room.code)?;
        Ok((
            JoinRoomResponse {
                room_code: room.code,
                token,
            },
            mutation,
        ))
    }

    pub fn set_nickname(&self, token: &str, nickname: &str) -> Result<Mutation, CoreError> {
        let player = self.store.player_by_token(token)?;
        let room = self.store.room_by_id(&player.room_id)?;
        self.ensure_open(&room)?;
        if room.phase != PlatformPhase::Lobby {
            return Err(CoreError::WrongPhase);
        }
        let nick = normalize_nickname(nickname)?;
        let players = self.store.players_in_room(&room.id)?;
        let taken = players.iter().any(|p| {
            p.id != player.id
                && p.nickname
                    .as_ref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&nick))
        });
        if taken {
            return Err(CoreError::NicknameTaken);
        }
        self.store.set_nickname(&player.id, &nick)?;
        self.mutation(&room.code)
    }

    pub fn reconnect(&self, token: &str) -> Result<Mutation, CoreError> {
        let player = self.store.player_by_token(token)?;
        let room = self.store.room_by_id(&player.room_id)?;
        if room.phase != PlatformPhase::Closed {
            self.ensure_open(&room)?;
        }
        self.store.set_connected(token, true)?;
        self.mutation(&room.code)
    }

    pub fn disconnect(&self, token: &str) -> Result<Mutation, CoreError> {
        let player = self.store.player_by_token(token)?;
        let room = self.store.room_by_id(&player.room_id)?;
        self.store.set_connected(token, false)?;
        self.mutation(&room.code)
    }

    pub fn public_view(&self, code: &str) -> Result<PublicView, CoreError> {
        Ok(self.mutation(&code.to_uppercase())?.public)
    }

    pub fn player_view(&self, token: &str) -> Result<PlayerView, CoreError> {
        let player = self.store.player_by_token(token)?;
        let mutation = self.mutation_by_room_id(&player.room_id)?;
        mutation
            .player_views
            .into_iter()
            .find(|(t, _)| t == token)
            .map(|(_, view)| view)
            .ok_or(CoreError::InvalidSession)
    }

    pub fn submit_action(
        &self,
        token: &str,
        action_id: &str,
        payload: &Value,
    ) -> Result<Mutation, CoreError> {
        match action_id {
            PLATFORM_NICKNAME => {
                let nick = payload
                    .get("nickname")
                    .and_then(Value::as_str)
                    .ok_or(CoreError::InvalidNickname)?;
                self.set_nickname(token, nick)
            }
            PLATFORM_START => self.start_match(token),
            PLATFORM_END => self.end_match(token),
            PLATFORM_RESTART => self.restart_match(token),
            PLATFORM_CLOSE => self.close_room(token),
            PLATFORM_SETTINGS => self.set_settings(token, payload.clone()),
            _ => self.game_action(token, action_id, payload),
        }
    }

    pub fn start_match(&self, token: &str) -> Result<Mutation, CoreError> {
        let (mut room, player, players, game) = self.host_context(token)?;
        if room.phase != PlatformPhase::Lobby {
            return Err(CoreError::WrongPhase);
        }
        let info = game.info();
        let n = players.len() as u32;
        if n < info.min_players {
            return Err(CoreError::TooFewPlayers);
        }
        if n > info.max_players {
            return Err(CoreError::TooManyPlayers);
        }
        if players.iter().any(|p| p.nickname.is_none()) {
            return Err(CoreError::NicknameRequired);
        }
        let _ = player;
        room.match_state = game.start(crate::game::StartContext {
            room_id: &room.id,
            players: &players,
            settings: &room.settings,
        })?;
        room.phase = PlatformPhase::Playing;
        self.store.clear_actions(&room.id)?;
        self.store.update_room(&room)?;
        self.mutation(&room.code)
    }

    pub fn set_settings(&self, token: &str, settings: Value) -> Result<Mutation, CoreError> {
        if !settings.is_object() {
            return Err(CoreError::InvalidSettings);
        }
        let (mut room, _, _, _) = self.host_context(token)?;
        if room.phase != PlatformPhase::Lobby {
            return Err(CoreError::WrongPhase);
        }
        room.settings = settings;
        self.store.update_room(&room)?;
        self.mutation(&room.code)
    }

    pub fn end_match(&self, token: &str) -> Result<Mutation, CoreError> {
        let (mut room, _, _, game) = self.host_context(token)?;
        if room.phase != PlatformPhase::Playing {
            return Err(CoreError::WrongPhase);
        }
        game.on_match_end(&room.id, &room.match_state)?;
        room.phase = PlatformPhase::Results;
        self.store.update_room(&room)?;
        self.mutation(&room.code)
    }

    pub fn restart_match(&self, token: &str) -> Result<Mutation, CoreError> {
        let (mut room, _, players, game) = self.host_context(token)?;
        if room.phase != PlatformPhase::Results {
            return Err(CoreError::WrongPhase);
        }
        room.match_state = game.start(crate::game::StartContext {
            room_id: &room.id,
            players: &players,
            settings: &room.settings,
        })?;
        room.phase = PlatformPhase::Playing;
        self.store.clear_actions(&room.id)?;
        self.store.update_room(&room)?;
        self.mutation(&room.code)
    }

    pub fn close_room(&self, token: &str) -> Result<Mutation, CoreError> {
        let (mut room, _, _, _) = self.host_context(token)?;
        if room.phase == PlatformPhase::Closed {
            return Err(CoreError::RoomClosed);
        }
        room.phase = PlatformPhase::Closed;
        self.store.update_room(&room)?;
        self.mutation(&room.code)
    }

    fn game_action(
        &self,
        token: &str,
        action_id: &str,
        payload: &Value,
    ) -> Result<Mutation, CoreError> {
        let player = self.store.player_by_token(token)?;
        let mut room = self.store.room_by_id(&player.room_id)?;
        self.ensure_open(&room)?;
        if room.phase != PlatformPhase::Playing {
            return Err(CoreError::WrongPhase);
        }
        let game = self.games.get(&room.game_id)?;
        let players = self.store.players_in_room(&room.id)?;
        let player_id = player.id.clone();
        let room_id = room.id.clone();
        let mut consume = |key: &str| self.store.consume_action(&room_id, &player_id, key);
        let result = {
            let ctx = make_action_context(
                &player_id,
                &players,
                &mut room.match_state,
                payload,
                action_id,
                &mut consume,
            );
            game.handle_action(ctx)?
        };
        if matches!(result, GameActionResult::Finished) {
            game.on_match_end(&room.id, &room.match_state)?;
            room.phase = PlatformPhase::Results;
        }
        self.store.update_room(&room)?;
        self.mutation(&room.code)
    }

    fn host_context(
        &self,
        token: &str,
    ) -> Result<
        (
            Room,
            Player,
            Vec<Player>,
            std::sync::Arc<dyn crate::game::GameModule>,
        ),
        CoreError,
    > {
        let player = self.store.player_by_token(token)?;
        if !player.is_host {
            return Err(CoreError::NotHost);
        }
        let room = self.store.room_by_id(&player.room_id)?;
        self.ensure_open(&room)?;
        let game = self.games.get(&room.game_id)?;
        let players = self.store.players_in_room(&room.id)?;
        Ok((room, player, players, game))
    }

    fn ensure_open(&self, room: &Room) -> Result<(), CoreError> {
        if room.phase == PlatformPhase::Closed {
            Err(CoreError::RoomClosed)
        } else {
            Ok(())
        }
    }

    fn unique_code(&self) -> Result<String, CoreError> {
        for _ in 0..32 {
            let code = random_code();
            if !self.store.code_exists(&code)? {
                return Ok(code);
            }
        }
        Err(CoreError::Game(
            "não foi possível gerar código da sala".into(),
        ))
    }

    fn mutation(&self, code: &str) -> Result<Mutation, CoreError> {
        let room = self.store.room_by_code(code)?;
        self.mutation_from_room(&room)
    }

    fn mutation_by_room_id(&self, room_id: &str) -> Result<Mutation, CoreError> {
        let room = self.store.room_by_id(room_id)?;
        self.mutation_from_room(&room)
    }

    fn mutation_from_room(&self, room: &Room) -> Result<Mutation, CoreError> {
        let game = self.games.get(&room.game_id)?;
        let info = game.info();
        let players = self.store.players_in_room(&room.id)?;
        let game_public = if room.phase == PlatformPhase::Lobby {
            Value::Null
        } else {
            game.public_state(&room.match_state, &room.phase)
        };
        let results = if room.phase == PlatformPhase::Results
            || (room.phase == PlatformPhase::Closed && !room.match_state.is_null())
        {
            Some(game.results(&room.match_state))
        } else {
            None
        };
        let public = PublicView {
            room_code: room.code.clone(),
            phase: room.phase.clone(),
            game: info,
            players: players
                .iter()
                .map(|p| PlayerPublic {
                    id: p.id.clone(),
                    nickname: p.nickname.clone(),
                    is_host: p.is_host,
                    connected: p.connected,
                })
                .collect(),
            game_public,
            results,
            settings: room.settings.clone(),
        };
        assert_no_player_secrets(&public);
        let mut player_views = Vec::new();
        for player in &players {
            let mut actions = platform_actions(player, &room.phase);
            let game_private = if room.phase == PlatformPhase::Playing
                || room.phase == PlatformPhase::Results
                || room.phase == PlatformPhase::Closed
            {
                if room.phase == PlatformPhase::Playing {
                    actions.extend(game.available_actions(
                        &room.match_state,
                        &player.id,
                        &room.phase,
                    ));
                }
                game.player_state(&room.match_state, &player.id, &room.phase)
            } else {
                Value::Null
            };
            player_views.push((
                player.token.clone(),
                PlayerView {
                    public: public.clone(),
                    player_id: player.id.clone(),
                    is_host: player.is_host,
                    nickname: player.nickname.clone(),
                    available_actions: actions,
                    game_private,
                },
            ));
        }
        Ok(Mutation {
            room_id: room.id.clone(),
            public,
            player_views,
        })
    }
}

fn platform_actions(player: &Player, phase: &PlatformPhase) -> Vec<AvailableAction> {
    let mut actions = Vec::new();
    if *phase == PlatformPhase::Lobby {
        actions.push(AvailableAction {
            id: PLATFORM_NICKNAME.into(),
            label: "Definir apelido".into(),
        });
    }
    if player.is_host {
        match phase {
            PlatformPhase::Lobby => {
                actions.push(AvailableAction {
                    id: PLATFORM_SETTINGS.into(),
                    label: "Configurar partida".into(),
                });
                actions.push(AvailableAction {
                    id: PLATFORM_START.into(),
                    label: "Iniciar partida".into(),
                });
            }
            PlatformPhase::Playing => actions.push(AvailableAction {
                id: PLATFORM_END.into(),
                label: "Encerrar partida".into(),
            }),
            PlatformPhase::Results => actions.push(AvailableAction {
                id: PLATFORM_RESTART.into(),
                label: "Nova partida".into(),
            }),
            PlatformPhase::Closed => {}
        }
        if *phase != PlatformPhase::Closed {
            actions.push(AvailableAction {
                id: PLATFORM_CLOSE.into(),
                label: "Encerrar sala".into(),
            });
        }
    }
    actions
}

fn normalize_nickname(raw: &str) -> Result<String, CoreError> {
    let nick = raw.trim();
    if nick.len() < 2 || nick.len() > 20 {
        return Err(CoreError::InvalidNickname);
    }
    if nick.chars().any(|c| c.is_control()) {
        return Err(CoreError::InvalidNickname);
    }
    Ok(nick.to_string())
}

fn random_code() -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    let mut rng = rand::thread_rng();
    (0..3)
        .map(|_| CHARS[rng.gen_range(0..CHARS.len())] as char)
        .collect()
}

fn assert_no_player_secrets(public: &PublicView) {
    let encoded = serde_json::to_string(&public.game_public).unwrap_or_default();
    debug_assert!(
        !encoded.contains("secret"),
        "visão pública não deve incluir campos secretos"
    );
}

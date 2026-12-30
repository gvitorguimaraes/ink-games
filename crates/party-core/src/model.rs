use party_types::{PhaseDeadline, PlatformPhase};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Room {
    pub id: String,
    pub code: String,
    pub game_id: String,
    pub phase: PlatformPhase,
    pub match_state: Value,
    pub settings: Value,
    pub revision: i64,
    pub timer: Option<RoomTimer>,
}

#[derive(Clone, Debug)]
pub struct RoomTimer {
    pub phase_key: String,
    pub deadline: PhaseDeadline,
}

#[derive(Clone, Debug)]
pub struct Player {
    pub id: String,
    pub room_id: String,
    pub token: String,
    pub nickname: Option<String>,
    pub is_host: bool,
    pub connected: bool,
}

#[derive(Debug)]
pub struct Mutation {
    pub room_id: String,
    pub public: party_types::PublicView,
    pub player_views: Vec<(String, party_types::PlayerView)>,
}

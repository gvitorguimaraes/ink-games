use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub min_players: u32,
    pub max_players: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PlatformPhase {
    Lobby,
    Playing,
    Results,
    Closed,
}

impl PlatformPhase {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Lobby => "lobby",
            Self::Playing => "playing",
            Self::Results => "results",
            Self::Closed => "closed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "lobby" => Some(Self::Lobby),
            "playing" => Some(Self::Playing),
            "results" => Some(Self::Results),
            "closed" => Some(Self::Closed),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlayerPublic {
    pub id: String,
    pub nickname: Option<String>,
    pub is_host: bool,
    pub connected: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PublicView {
    pub room_code: String,
    pub phase: PlatformPhase,
    pub game: GameInfo,
    pub players: Vec<PlayerPublic>,
    pub game_public: serde_json::Value,
    pub results: Option<serde_json::Value>,
    #[serde(default)]
    pub settings: serde_json::Value,
    /// Monotonic revision of the committed room snapshot.
    #[serde(default)]
    pub revision: i64,
    #[serde(default)]
    pub timer: Option<PhaseDeadline>,
    #[serde(default)]
    pub server_now_ms: i64,
}

/// Opaque ID changes every time a timed phase starts, even on match restart.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhaseDeadline {
    pub id: String,
    pub deadline_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AvailableAction {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PlayerView {
    pub public: PublicView,
    pub player_id: String,
    pub is_host: bool,
    pub nickname: Option<String>,
    pub available_actions: Vec<AvailableAction>,
    pub game_private: serde_json::Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CreateRoomResponse {
    pub room_code: String,
    pub token: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct JoinRoomResponse {
    pub room_code: String,
    pub token: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SubmitActionRequest {
    pub action_id: String,
    pub payload: serde_json::Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsServerMessage {
    Public { view: PublicView },
    Player { view: PlayerView },
    Error { message: String },
}

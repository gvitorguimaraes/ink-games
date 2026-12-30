use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use party_types::{PhaseDeadline, PlatformPhase};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::Value;

use crate::error::CoreError;
use crate::model::{Player, Room, RoomTimer};

pub struct SqliteStore {
    conn: Mutex<Connection>,
}

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self, CoreError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        migrate(&tx)?;
        tx.commit()?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn transaction<T>(
        &self,
        behavior: TransactionBehavior,
        run: impl FnOnce(&StoreSession<'_>) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let mut conn = self.conn.lock().expect("store mutex");
        let tx = conn.transaction_with_behavior(behavior)?;
        let value = run(&StoreSession { conn: &tx })?;
        tx.commit()?;
        Ok(value)
    }
}

/// All reads and writes in one operation use the same SQLite transaction.
pub struct StoreSession<'a> {
    conn: &'a Connection,
}

impl StoreSession<'_> {
    pub fn connection(&self) -> &Connection {
        self.conn
    }

    pub fn insert_room(&self, room: &Room) -> Result<(), CoreError> {
        let conn = self.conn;
        conn.execute(
            "INSERT INTO rooms (id, code, game_id, phase, match_state, settings, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                room.id,
                room.code,
                room.game_id,
                room.phase.as_str(),
                room.match_state.to_string(),
                room.settings.to_string(),
                now_secs()
            ],
        )?;
        Ok(())
    }

    pub fn insert_player(&self, player: &Player) -> Result<(), CoreError> {
        let conn = self.conn;
        conn.execute(
            "INSERT INTO players (id, room_id, token, nickname, is_host, connected, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                player.id,
                player.room_id,
                player.token,
                player.nickname,
                player.is_host as i32,
                player.connected as i32,
                now_secs()
            ],
        )?;
        Ok(())
    }

    pub fn room_by_code(&self, code: &str) -> Result<Room, CoreError> {
        let conn = self.conn;
        conn.query_row(
            "SELECT id, code, game_id, phase, match_state, settings, revision, timer_key, timer_id, deadline_at_ms FROM rooms WHERE code = ?1",
            [code],
            row_to_room,
        )
        .optional()?
        .ok_or(CoreError::RoomNotFound)
    }

    pub fn room_by_id(&self, id: &str) -> Result<Room, CoreError> {
        let conn = self.conn;
        conn.query_row(
            "SELECT id, code, game_id, phase, match_state, settings, revision, timer_key, timer_id, deadline_at_ms FROM rooms WHERE id = ?1",
            [id],
            row_to_room,
        )
        .optional()?
        .ok_or(CoreError::RoomNotFound)
    }

    pub fn player_by_token(&self, token: &str) -> Result<Player, CoreError> {
        let conn = self.conn;
        conn.query_row(
            "SELECT id, room_id, token, nickname, is_host, connected FROM players WHERE token = ?1",
            [token],
            row_to_player,
        )
        .optional()?
        .ok_or(CoreError::InvalidSession)
    }

    pub fn players_in_room(&self, room_id: &str) -> Result<Vec<Player>, CoreError> {
        let conn = self.conn;
        let mut stmt = conn.prepare(
            "SELECT id, room_id, token, nickname, is_host, connected
             FROM players WHERE room_id = ?1 ORDER BY created_at ASC, rowid ASC",
        )?;
        let rows = stmt.query_map([room_id], row_to_player)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(CoreError::from)
    }

    pub fn set_nickname(&self, player_id: &str, nickname: &str) -> Result<(), CoreError> {
        let conn = self.conn;
        conn.execute(
            "UPDATE players SET nickname = ?1 WHERE id = ?2",
            params![nickname, player_id],
        )?;
        Ok(())
    }

    pub fn set_connected(&self, token: &str, connected: bool) -> Result<(), CoreError> {
        let conn = self.conn;
        let n = conn.execute(
            "UPDATE players SET connected = ?1 WHERE token = ?2",
            params![connected as i32, token],
        )?;
        if n == 0 {
            return Err(CoreError::InvalidSession);
        }
        Ok(())
    }

    pub fn update_room(&self, room: &Room) -> Result<(), CoreError> {
        let conn = self.conn;
        conn.execute(
            "UPDATE rooms SET phase = ?1, match_state = ?2, settings = ?3,
             timer_key = ?4, timer_id = ?5, deadline_at_ms = ?6, revision = revision + 1 WHERE id = ?7",
            params![
                room.phase.as_str(),
                room.match_state.to_string(),
                room.settings.to_string(),
                room.timer.as_ref().map(|t| &t.phase_key),
                room.timer.as_ref().map(|t| &t.deadline.id),
                room.timer.as_ref().map(|t| t.deadline.deadline_at_ms),
                room.id
            ],
        )?;
        Ok(())
    }

    pub fn bump_revision(&self, room_id: &str) -> Result<(), CoreError> {
        self.conn.execute(
            "UPDATE rooms SET revision = revision + 1 WHERE id = ?1",
            [room_id],
        )?;
        Ok(())
    }

    pub fn due_room_ids(&self, now_ms: i64) -> Result<Vec<String>, CoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM rooms WHERE phase = 'playing' AND deadline_at_ms <= ?1 ORDER BY deadline_at_ms, id"
        )?;
        let rows = stmt.query_map([now_ms], |row| row.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn clear_actions(&self, room_id: &str) -> Result<(), CoreError> {
        let conn = self.conn;
        conn.execute("DELETE FROM consumed_actions WHERE room_id = ?1", [room_id])?;
        Ok(())
    }

    pub fn consume_action(
        &self,
        room_id: &str,
        player_id: &str,
        action_key: &str,
    ) -> Result<(), CoreError> {
        let conn = self.conn;
        let result = conn.execute(
            "INSERT INTO consumed_actions (room_id, player_id, action_key) VALUES (?1, ?2, ?3)",
            params![room_id, player_id, action_key],
        );
        match result {
            Ok(_) => Ok(()),
            Err(rusqlite::Error::SqliteFailure(info, _))
                if info.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                Err(CoreError::DuplicateAction)
            }
            Err(err) => Err(err.into()),
        }
    }

    pub fn code_exists(&self, code: &str) -> Result<bool, CoreError> {
        let conn = self.conn;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM rooms WHERE code = ?1",
            [code],
            |row| row.get(0),
        )?;
        Ok(count > 0)
    }
}

fn migrate(conn: &Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS rooms (
            id TEXT PRIMARY KEY,
            code TEXT NOT NULL UNIQUE,
            game_id TEXT NOT NULL,
            phase TEXT NOT NULL,
            match_state TEXT NOT NULL DEFAULT 'null',
            settings TEXT NOT NULL DEFAULT '{}',
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS players (
            id TEXT PRIMARY KEY,
            room_id TEXT NOT NULL,
            token TEXT NOT NULL UNIQUE,
            nickname TEXT,
            is_host INTEGER NOT NULL,
            connected INTEGER NOT NULL,
            created_at INTEGER NOT NULL,
            FOREIGN KEY(room_id) REFERENCES rooms(id)
        );
        CREATE TABLE IF NOT EXISTS consumed_actions (
            room_id TEXT NOT NULL,
            player_id TEXT NOT NULL,
            action_key TEXT NOT NULL,
            PRIMARY KEY (room_id, player_id, action_key)
        );
        ",
    )?;
    ensure_column(conn, "rooms", "settings", "TEXT NOT NULL DEFAULT '{}'")?;
    ensure_column(conn, "rooms", "revision", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "rooms", "timer_key", "TEXT")?;
    ensure_column(conn, "rooms", "timer_id", "TEXT")?;
    ensure_column(conn, "rooms", "deadline_at_ms", "INTEGER")?;
    conn.execute_batch("CREATE INDEX IF NOT EXISTS rooms_due_deadline ON rooms(deadline_at_ms) WHERE phase = 'playing' AND deadline_at_ms IS NOT NULL")?;
    Ok(())
}

fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    decl: &str,
) -> Result<(), CoreError> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let names: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<Vec<_>, _>>()?;
    if !names.iter().any(|n| n == column) {
        conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"),
            [],
        )?;
    }
    Ok(())
}

fn row_to_room(row: &rusqlite::Row<'_>) -> rusqlite::Result<Room> {
    let phase_raw: String = row.get(3)?;
    let state_raw: String = row.get(4)?;
    let phase = PlatformPhase::parse(&phase_raw).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "fase inválida",
            )),
        )
    })?;
    let match_state: Value = serde_json::from_str(&state_raw).unwrap_or(Value::Null);
    let settings_raw: String = row.get(5).unwrap_or_else(|_| "{}".into());
    let settings: Value = serde_json::from_str(&settings_raw).unwrap_or(serde_json::json!({}));
    let timer_key: Option<String> = row.get(7)?;
    let timer_id: Option<String> = row.get(8)?;
    let deadline_at_ms: Option<i64> = row.get(9)?;
    let timer = match (timer_key, timer_id, deadline_at_ms) {
        (Some(phase_key), Some(id), Some(deadline_at_ms)) => Some(RoomTimer {
            phase_key,
            deadline: PhaseDeadline { id, deadline_at_ms },
        }),
        (None, None, None) => None,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    Ok(Room {
        id: row.get(0)?,
        code: row.get(1)?,
        game_id: row.get(2)?,
        phase,
        match_state,
        settings,
        revision: row.get(6)?,
        timer,
    })
}

fn row_to_player(row: &rusqlite::Row<'_>) -> rusqlite::Result<Player> {
    let is_host: i32 = row.get(4)?;
    let connected: i32 = row.get(5)?;
    Ok(Player {
        id: row.get(0)?,
        room_id: row.get(1)?,
        token: row.get(2)?,
        nickname: row.get(3)?,
        is_host: is_host != 0,
        connected: connected != 0,
    })
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

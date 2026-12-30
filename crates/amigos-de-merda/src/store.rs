use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

use crate::engine::{join_id_list, merge_used, parse_id_list, Question};

#[derive(Debug)]
pub enum StoreError {
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for StoreError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Db(value)
    }
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Db(err) => write!(f, "{err}"),
        }
    }
}

pub struct QuestionStore {
    conn: Mutex<Connection>,
}

impl QuestionStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn insert_many(&self, texts: &[String]) -> Result<Vec<Question>, StoreError> {
        let conn = self.conn.lock().expect("questions mutex");
        let mut out = Vec::new();
        for text in texts {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            conn.execute("INSERT INTO amigos_questions (text) VALUES (?1)", [trimmed])?;
            let id = conn.last_insert_rowid();
            out.push(Question {
                id,
                text: trimmed.to_string(),
            });
        }
        Ok(out)
    }

    pub fn list(&self) -> Result<Vec<Question>, StoreError> {
        let conn = self.conn.lock().expect("questions mutex");
        Self::list_on(&conn)
    }

    fn list_on(conn: &Connection) -> Result<Vec<Question>, StoreError> {
        let mut stmt = conn.prepare("SELECT id, text FROM amigos_questions ORDER BY id ASC")?;
        let rows = stmt.query_map([], |row| {
            Ok(Question {
                id: row.get(0)?,
                text: row.get(1)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(StoreError::from)
    }

    pub fn delete(&self, id: i64) -> Result<bool, StoreError> {
        let conn = self.conn.lock().expect("questions mutex");
        let n = conn.execute("DELETE FROM amigos_questions WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    pub fn unused_for_room(&self, room_id: &str) -> Result<Vec<Question>, StoreError> {
        let conn = self.conn.lock().expect("questions mutex");
        Self::unused_for_room_on(&conn, room_id)
    }

    pub(crate) fn unused_for_room_on(
        conn: &Connection,
        room_id: &str,
    ) -> Result<Vec<Question>, StoreError> {
        let used = Self::used_ids_on(conn, room_id)?;
        let all = Self::list_on(conn)?;
        Ok(all.into_iter().filter(|q| !used.contains(&q.id)).collect())
    }

    pub fn used_ids(&self, room_id: &str) -> Result<Vec<i64>, StoreError> {
        let conn = self.conn.lock().expect("questions mutex");
        Self::used_ids_on(&conn, room_id)
    }

    fn used_ids_on(conn: &Connection, room_id: &str) -> Result<Vec<i64>, StoreError> {
        let raw: Option<String> = conn
            .query_row(
                "SELECT question_ids FROM amigos_room_used WHERE room_id = ?1",
                [room_id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(raw.map(|s| parse_id_list(&s)).unwrap_or_default())
    }

    pub fn append_used(&self, room_id: &str, extra: &[i64]) -> Result<(), StoreError> {
        let mut conn = self.conn.lock().expect("questions mutex");
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        Self::append_used_on(&tx, room_id, extra)?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn append_used_on(
        conn: &Connection,
        room_id: &str,
        extra: &[i64],
    ) -> Result<(), StoreError> {
        let previous = Self::used_ids_on(conn, room_id)?;
        let merged = merge_used(&previous, extra);
        let joined = join_id_list(&merged);
        conn.execute(
            "INSERT INTO amigos_room_used (room_id, question_ids) VALUES (?1, ?2)
             ON CONFLICT(room_id) DO UPDATE SET question_ids = excluded.question_ids",
            params![room_id, joined],
        )?;
        Ok(())
    }
}

fn migrate(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS amigos_questions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            text TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS amigos_room_used (
            room_id TEXT PRIMARY KEY,
            question_ids TEXT NOT NULL DEFAULT ''
        );
        ",
    )?;
    Ok(())
}

pub fn open_shared(path: PathBuf) -> Result<QuestionStore, StoreError> {
    QuestionStore::open(&path)
}

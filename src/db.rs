use std::path::Path;
use std::sync::{Arc, Mutex};

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use crate::error::{AppError, AppResult};

/// Kinds of JSON documents the generic store accepts.
pub const KINDS: &[&str] = &[
    "character",
    "chat",
    "persona",
    "world",
    "group",
    "preset",
    "connection",
    "settings",
];

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Doc {
    pub kind: String,
    pub id: String,
    pub updated_at: i64,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub data: Value,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Message {
    pub id: String,
    pub chat_id: String,
    pub seq: f64,
    pub data: Value,
}

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode=WAL;
            PRAGMA synchronous=NORMAL;
            PRAGMA foreign_keys=ON;
            CREATE TABLE IF NOT EXISTS docs (
                kind TEXT NOT NULL,
                id TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                deleted INTEGER NOT NULL DEFAULT 0,
                data TEXT NOT NULL,
                PRIMARY KEY (kind, id)
            );
            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                chat_id TEXT NOT NULL,
                seq REAL NOT NULL,
                data TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS messages_chat ON messages(chat_id, seq);
            CREATE TABLE IF NOT EXISTS blobs (
                id TEXT PRIMARY KEY,
                mime TEXT NOT NULL,
                data BLOB NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS secrets (
                id TEXT PRIMARY KEY,
                value TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sessions (
                token TEXT PRIMARY KEY,
                created_at INTEGER NOT NULL,
                last_seen INTEGER NOT NULL,
                label TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        )?;
        Ok(Db(Arc::new(Mutex::new(conn))))
    }

    /// Runs a closure on the connection in a blocking thread.
    pub async fn run<T, F>(&self, f: F) -> AppResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> AppResult<T> + Send + 'static,
    {
        let db = self.0.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = db.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut conn)
        })
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    }
}

pub fn check_kind(kind: &str) -> AppResult<()> {
    if KINDS.contains(&kind) {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!("unknown kind {kind}")))
    }
}

pub fn get_doc(conn: &Connection, kind: &str, id: &str) -> AppResult<Option<Doc>> {
    Ok(conn
        .query_row(
            "SELECT updated_at, deleted, data FROM docs WHERE kind=?1 AND id=?2",
            params![kind, id],
            |r| {
                Ok(Doc {
                    kind: kind.to_string(),
                    id: id.to_string(),
                    updated_at: r.get(0)?,
                    deleted: r.get::<_, i64>(1)? != 0,
                    data: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(Value::Null),
                })
            },
        )
        .optional()?)
}

pub fn put_doc(conn: &Connection, doc: &Doc) -> AppResult<()> {
    conn.execute(
        "INSERT INTO docs(kind,id,updated_at,deleted,data) VALUES(?1,?2,?3,?4,?5)
         ON CONFLICT(kind,id) DO UPDATE SET updated_at=excluded.updated_at, deleted=excluded.deleted, data=excluded.data",
        params![
            doc.kind,
            doc.id,
            doc.updated_at,
            doc.deleted as i64,
            serde_json::to_string(&doc.data)?
        ],
    )?;
    Ok(())
}

/// Soft delete, so sync can propagate the deletion.
pub fn delete_doc(conn: &Connection, kind: &str, id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE docs SET deleted=1, data='{}', updated_at=?3 WHERE kind=?1 AND id=?2",
        params![kind, id, now_ms()],
    )?;
    if kind == "chat" {
        conn.execute("DELETE FROM messages WHERE chat_id=?1", params![id])?;
    }
    if kind == "connection" {
        conn.execute("DELETE FROM secrets WHERE id=?1", params![id])?;
    }
    Ok(())
}

pub fn list_docs(conn: &Connection, kind: &str) -> AppResult<Vec<Doc>> {
    let mut st = conn.prepare(
        "SELECT id, updated_at, data FROM docs WHERE kind=?1 AND deleted=0 ORDER BY updated_at DESC",
    )?;
    let rows = st
        .query_map(params![kind], |r| {
            Ok(Doc {
                kind: kind.to_string(),
                id: r.get(0)?,
                updated_at: r.get(1)?,
                deleted: false,
                data: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(Value::Null),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn touch_doc(conn: &Connection, kind: &str, id: &str) -> AppResult<i64> {
    let t = now_ms();
    conn.execute(
        "UPDATE docs SET updated_at=?3 WHERE kind=?1 AND id=?2",
        params![kind, id, t],
    )?;
    Ok(t)
}

pub fn get_messages(conn: &Connection, chat_id: &str) -> AppResult<Vec<Message>> {
    let mut st =
        conn.prepare("SELECT id, seq, data FROM messages WHERE chat_id=?1 ORDER BY seq ASC")?;
    let rows = st
        .query_map(params![chat_id], |r| {
            Ok(Message {
                id: r.get(0)?,
                chat_id: chat_id.to_string(),
                seq: r.get(1)?,
                data: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(Value::Null),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn put_message(conn: &Connection, m: &Message) -> AppResult<()> {
    conn.execute(
        "INSERT INTO messages(id,chat_id,seq,data) VALUES(?1,?2,?3,?4)
         ON CONFLICT(id) DO UPDATE SET chat_id=excluded.chat_id, seq=excluded.seq, data=excluded.data",
        params![m.id, m.chat_id, m.seq, serde_json::to_string(&m.data)?],
    )?;
    Ok(())
}

pub fn replace_messages(conn: &Connection, chat_id: &str, msgs: &[Message]) -> AppResult<()> {
    conn.execute("DELETE FROM messages WHERE chat_id=?1", params![chat_id])?;
    for m in msgs {
        put_message(conn, m)?;
    }
    Ok(())
}

pub fn get_meta(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM meta WHERE key=?1", params![key], |r| {
            r.get(0)
        })
        .optional()?)
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn put_blob(conn: &Connection, mime: &str, data: &[u8]) -> AppResult<String> {
    use sha2::{Digest, Sha256};
    let id = hex::encode(&Sha256::digest(data)[..16]);
    conn.execute(
        "INSERT OR IGNORE INTO blobs(id,mime,data,created_at) VALUES(?1,?2,?3,?4)",
        params![id, mime, data, now_ms()],
    )?;
    Ok(id)
}

pub fn get_blob(conn: &Connection, id: &str) -> AppResult<Option<(String, Vec<u8>)>> {
    Ok(conn
        .query_row(
            "SELECT mime, data FROM blobs WHERE id=?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

pub fn get_secret(conn: &Connection, id: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM secrets WHERE id=?1", params![id], |r| {
            r.get(0)
        })
        .optional()?)
}

pub fn set_secret(conn: &Connection, id: &str, value: &str) -> AppResult<()> {
    if value.is_empty() {
        conn.execute("DELETE FROM secrets WHERE id=?1", params![id])?;
    } else {
        conn.execute(
            "INSERT INTO secrets(id,value,updated_at) VALUES(?1,?2,?3)
             ON CONFLICT(id) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
            params![id, value, now_ms()],
        )?;
    }
    Ok(())
}

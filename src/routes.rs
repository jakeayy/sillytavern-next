use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::card;
use crate::db::{self, Doc, Message, new_id, now_ms};
use crate::error::{AppError, AppResult};

const CHAR_SUMMARY_FIELDS: &[&str] = &[
    "name",
    "tags",
    "fav",
    "avatar",
    "creator",
    "chub",
    "last_chat_at",
];

fn summarize_character(data: &Value) -> Value {
    let mut out = json!({});
    for k in CHAR_SUMMARY_FIELDS {
        if let Some(v) = data.get(*k) {
            out[*k] = v.clone();
        }
    }
    let notes = data
        .get("creator_notes")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    out["creator_notes"] = json!(notes.chars().take(160).collect::<String>());
    out
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    full: bool,
}

pub async fn list_docs(
    State(st): State<AppState>,
    Path(kind): Path<String>,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Value>> {
    db::check_kind(&kind)?;
    let docs = st
        .db
        .run(move |c| {
            let mut docs = db::list_docs(c, &kind)?;
            if kind == "character" && !q.full {
                for d in &mut docs {
                    d.data = summarize_character(&d.data);
                }
            }
            if kind == "connection" {
                for d in &mut docs {
                    d.data["has_key"] = json!(db::get_secret(c, &d.id)?.is_some());
                }
            }
            Ok(docs)
        })
        .await?;
    Ok(Json(json!(docs)))
}

pub async fn get_doc(
    State(st): State<AppState>,
    Path((kind, id)): Path<(String, String)>,
) -> AppResult<Json<Doc>> {
    db::check_kind(&kind)?;
    let doc = st
        .db
        .run(move |c| {
            let mut d = db::get_doc(c, &kind, &id)?
                .filter(|d| !d.deleted)
                .ok_or(AppError::NotFound)?;
            if kind == "connection" {
                d.data["has_key"] = json!(db::get_secret(c, &id)?.is_some());
            }
            Ok(d)
        })
        .await?;
    Ok(Json(doc))
}

/// Moves `api_key` out of connection docs into the secrets table.
fn split_secret(c: &rusqlite::Connection, kind: &str, id: &str, data: &mut Value) -> AppResult<()> {
    if kind != "connection" {
        return Ok(());
    }
    if let Some(obj) = data.as_object_mut() {
        if let Some(Value::String(k)) = obj.remove("api_key") {
            db::set_secret(c, id, k.trim())?;
        }
        obj.remove("has_key");
    }
    Ok(())
}

fn save(
    st: &AppState,
    kind: String,
    id: String,
    mut data: Value,
) -> impl Future<Output = AppResult<Json<Value>>> {
    let db = st.db.clone();
    async move {
        db::check_kind(&kind)?;
        if !data.is_object() {
            return Err(AppError::BadRequest("data must be an object".into()));
        }
        db.run(move |c| {
            split_secret(c, &kind, &id, &mut data)?;
            let doc = Doc {
                kind,
                id,
                updated_at: now_ms(),
                deleted: false,
                data,
            };
            db::put_doc(c, &doc)?;
            Ok(Json(json!({"id": doc.id, "updated_at": doc.updated_at})))
        })
        .await
    }
}

pub async fn create_doc(
    State(st): State<AppState>,
    Path(kind): Path<String>,
    Json(data): Json<Value>,
) -> AppResult<Json<Value>> {
    save(&st, kind, new_id(), data).await
}

pub async fn put_doc(
    State(st): State<AppState>,
    Path((kind, id)): Path<(String, String)>,
    Json(data): Json<Value>,
) -> AppResult<Json<Value>> {
    if id.is_empty() || id.len() > 64 {
        return Err(AppError::BadRequest("bad id".into()));
    }
    save(&st, kind, id, data).await
}

pub async fn delete_doc(
    State(st): State<AppState>,
    Path((kind, id)): Path<(String, String)>,
) -> AppResult<Json<Value>> {
    db::check_kind(&kind)?;
    st.db
        .run(move |c| {
            if kind == "character" || kind == "group" {
                let field = if kind == "character" { "character_id" } else { "group_id" };
                let chats: Vec<String> = c
                    .prepare(&format!(
                        "SELECT id FROM docs WHERE kind='chat' AND deleted=0 AND json_extract(data,'$.{field}')=?1"
                    ))?
                    .query_map([&id], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
                for chat in chats {
                    db::delete_doc(c, "chat", &chat)?;
                }
            }
            db::delete_doc(c, &kind, &id)
        })
        .await?;
    Ok(Json(json!({"ok": true})))
}

#[derive(Deserialize)]
pub struct ChatQuery {
    character_id: Option<String>,
    group_id: Option<String>,
}

pub async fn list_chats(
    State(st): State<AppState>,
    Query(q): Query<ChatQuery>,
) -> AppResult<Json<Value>> {
    let out = st
        .db
        .run(move |c| {
            let (field, val) = match (&q.character_id, &q.group_id) {
                (Some(v), _) => ("character_id", v.clone()),
                (_, Some(v)) => ("group_id", v.clone()),
                _ => ("", String::new()),
            };
            let sql = format!(
                "SELECT d.id, d.updated_at, d.data,
                    (SELECT COUNT(*) FROM messages m WHERE m.chat_id=d.id),
                    (SELECT m.data FROM messages m WHERE m.chat_id=d.id ORDER BY m.seq DESC LIMIT 1)
                 FROM docs d WHERE d.kind='chat' AND d.deleted=0 {}
                 ORDER BY d.updated_at DESC",
                if field.is_empty() { String::new() } else { format!("AND json_extract(d.data,'$.{field}')=?1") }
            );
            let mut stmt = c.prepare(&sql)?;
            let map = |r: &rusqlite::Row| -> rusqlite::Result<Value> {
                let last: Option<String> = r.get(4)?;
                let preview = last
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                    .map(|m| {
                        let i = m["swipe_id"].as_u64().unwrap_or(0) as usize;
                        let text = m["swipes"][i].as_str().unwrap_or("");
                        text.chars().take(120).collect::<String>()
                    })
                    .unwrap_or_default();
                Ok(json!({
                    "id": r.get::<_, String>(0)?,
                    "updated_at": r.get::<_, i64>(1)?,
                    "data": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or(Value::Null),
                    "message_count": r.get::<_, i64>(3)?,
                    "preview": preview,
                }))
            };
            let rows: Vec<Value> = if field.is_empty() {
                stmt.query_map([], map)?.collect::<Result<_, _>>()?
            } else {
                stmt.query_map([&val], map)?.collect::<Result<_, _>>()?
            };
            Ok(rows)
        })
        .await?;
    Ok(Json(json!(out)))
}

pub async fn get_messages(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Vec<Message>>> {
    Ok(Json(st.db.run(move |c| db::get_messages(c, &id)).await?))
}

#[derive(Deserialize)]
pub struct MsgIn {
    id: Option<String>,
    seq: f64,
    data: Value,
}

fn chat_exists(c: &rusqlite::Connection, id: &str) -> AppResult<()> {
    db::get_doc(c, "chat", id)?
        .filter(|d| !d.deleted)
        .ok_or(AppError::NotFound)?;
    Ok(())
}

pub async fn put_message(
    State(st): State<AppState>,
    Path((chat_id, mid)): Path<(String, String)>,
    Json(m): Json<MsgIn>,
) -> AppResult<Json<Value>> {
    let t = st
        .db
        .run(move |c| {
            let tx = c.transaction()?;
            chat_exists(&tx, &chat_id)?;
            db::put_message(
                &tx,
                &Message {
                    id: mid,
                    chat_id: chat_id.clone(),
                    seq: m.seq,
                    data: m.data,
                },
            )?;
            let t = db::touch_doc(&tx, "chat", &chat_id)?;
            tx.commit()?;
            Ok(t)
        })
        .await?;
    Ok(Json(json!({"ok": true, "updated_at": t})))
}

pub async fn delete_message(
    State(st): State<AppState>,
    Path((chat_id, mid)): Path<(String, String)>,
) -> AppResult<Json<Value>> {
    st.db
        .run(move |c| {
            c.execute(
                "DELETE FROM messages WHERE id=?1 AND chat_id=?2",
                [&mid, &chat_id],
            )?;
            db::touch_doc(c, "chat", &chat_id)?;
            Ok(())
        })
        .await?;
    Ok(Json(json!({"ok": true})))
}

pub async fn replace_messages(
    State(st): State<AppState>,
    Path(chat_id): Path<String>,
    Json(msgs): Json<Vec<MsgIn>>,
) -> AppResult<Json<Value>> {
    st.db
        .run(move |c| {
            let tx = c.transaction()?;
            chat_exists(&tx, &chat_id)?;
            let msgs: Vec<Message> = msgs
                .into_iter()
                .map(|m| Message {
                    id: m.id.unwrap_or_else(new_id),
                    chat_id: chat_id.clone(),
                    seq: m.seq,
                    data: m.data,
                })
                .collect();
            db::replace_messages(&tx, &chat_id, &msgs)?;
            db::touch_doc(&tx, "chat", &chat_id)?;
            tx.commit()?;
            Ok(())
        })
        .await?;
    Ok(Json(json!({"ok": true})))
}

fn sniff_mime(b: &[u8]) -> &'static str {
    if b.starts_with(b"\x89PNG") {
        "image/png"
    } else if b.starts_with(&[0xff, 0xd8]) {
        "image/jpeg"
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        "image/webp"
    } else if b.starts_with(b"GIF8") {
        "image/gif"
    } else {
        "application/octet-stream"
    }
}

pub async fn upload_blob(State(st): State<AppState>, body: Bytes) -> AppResult<Json<Value>> {
    let mime = sniff_mime(&body);
    if !mime.starts_with("image/") {
        return Err(AppError::BadRequest("only images are accepted".into()));
    }
    let id = st.db.run(move |c| db::put_blob(c, mime, &body)).await?;
    Ok(Json(json!({"id": id})))
}

pub async fn get_blob(State(st): State<AppState>, Path(id): Path<String>) -> AppResult<Response> {
    let (mime, data) = st
        .db
        .run(move |c| db::get_blob(c, &id))
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((
        [
            (header::CONTENT_TYPE, mime),
            (
                header::CACHE_CONTROL,
                "public, max-age=31536000, immutable".into(),
            ),
        ],
        data,
    )
        .into_response())
}

/// Stores a parsed card and its avatar as a new character.
pub async fn store_character(
    st: &AppState,
    mut data: Value,
    avatar: Option<Vec<u8>>,
) -> AppResult<Value> {
    let id = new_id();
    st.db
        .run(move |c| {
            if let Some(img) = avatar {
                let mime = sniff_mime(&img);
                if mime.starts_with("image/") {
                    data["avatar"] = json!(db::put_blob(c, mime, &img)?);
                }
            }
            let doc = Doc {
                kind: "character".into(),
                id: id.clone(),
                updated_at: now_ms(),
                deleted: false,
                data,
            };
            db::put_doc(c, &doc)?;
            Ok(json!({"id": doc.id, "updated_at": doc.updated_at, "data": doc.data}))
        })
        .await
}

pub fn parse_card_bytes(body: &[u8]) -> AppResult<(Value, Option<Vec<u8>>)> {
    let trimmed = body.iter().find(|b| !b.is_ascii_whitespace());
    if trimmed == Some(&b'{') {
        let v: Value = serde_json::from_slice(body)?;
        return Ok((card::normalize(&v), None));
    }
    let png = card::ensure_png(body).map_err(|e| AppError::BadRequest(e.to_string()))?;
    let v = card::read_png_card(&png).map_err(|e| AppError::BadRequest(e.to_string()))?;
    Ok((card::normalize(&v), Some(png)))
}

pub async fn import_character(State(st): State<AppState>, body: Bytes) -> AppResult<Json<Value>> {
    let (data, avatar) = parse_card_bytes(&body)?;
    Ok(Json(store_character(&st, data, avatar).await?))
}

async fn load_character(st: &AppState, id: String) -> AppResult<(Value, Option<Vec<u8>>)> {
    st.db
        .run(move |c| {
            let doc = db::get_doc(c, "character", &id)?
                .filter(|d| !d.deleted)
                .ok_or(AppError::NotFound)?;
            let avatar = match doc.data.get("avatar").and_then(|a| a.as_str()) {
                Some(a) => db::get_blob(c, a)?.map(|b| b.1),
                None => None,
            };
            Ok((doc.data, avatar))
        })
        .await
}

fn file_name(data: &Value, ext: &str) -> String {
    let name: String = data["name"]
        .as_str()
        .unwrap_or("character")
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .collect();
    format!(
        "attachment; filename=\"{}.{ext}\"",
        if name.is_empty() {
            "character"
        } else {
            name.trim()
        }
    )
}

pub async fn export_png(State(st): State<AppState>, Path(id): Path<String>) -> AppResult<Response> {
    let (data, avatar) = load_character(&st, id).await?;
    let base = avatar.unwrap_or_else(card::placeholder_png);
    let png = card::write_png_card(&base, &data).map_err(|e| AppError::Internal(e.to_string()))?;
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, "image/png".parse().unwrap());
    h.insert(
        header::CONTENT_DISPOSITION,
        file_name(&data, "png").parse().unwrap(),
    );
    Ok((h, png).into_response())
}

pub async fn export_json(
    State(st): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Response> {
    let (data, _) = load_character(&st, id).await?;
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    h.insert(
        header::CONTENT_DISPOSITION,
        file_name(&data, "json").parse().unwrap(),
    );
    Ok((h, serde_json::to_vec_pretty(&card::to_v2(&data))?).into_response())
}

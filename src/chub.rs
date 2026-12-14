//! chub.ai integration: search proxy and card/lorebook import.

use axum::Json;
use axum::extract::{RawQuery, State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::card;
use crate::db::{self, Doc, new_id, now_ms};
use crate::error::{AppError, AppResult};
use crate::routes::{parse_card_bytes, store_character};

const API: &str = "https://api.chub.ai";
const AVATARS: &str = "https://avatars.charhub.io/avatars";

pub async fn search(State(st): State<AppState>, RawQuery(q): RawQuery) -> AppResult<Json<Value>> {
    let url = format!("{API}/search?{}", q.unwrap_or_default());
    let res = st
        .http
        .get(url)
        .header("accept", "application/json")
        .send()
        .await?;
    let status = res.status();
    if !status.is_success() {
        return Err(AppError::Upstream(format!("chub.ai returned {status}")));
    }
    let mut v: Value = res.json().await?;
    // Search results embed full definitions; drop them to keep the payload small.
    let nodes = if v["data"]["nodes"].is_array() {
        &mut v["data"]["nodes"]
    } else {
        &mut v["nodes"]
    };
    if let Some(list) = nodes.as_array_mut() {
        for n in list {
            if let Some(o) = n.as_object_mut() {
                o.retain(|k, _| !k.starts_with("related_") && k != "definition" && k != "labels");
            }
        }
    }
    Ok(Json(v))
}

/// Accepts "creator/name", "characters/creator/name" or a full chub URL.
fn clean_path(input: &str) -> (String, bool) {
    let mut p = input.trim().to_string();
    for prefix in ["https://", "http://"] {
        if let Some(rest) = p.strip_prefix(prefix) {
            p = rest.split_once('/').map(|x| x.1).unwrap_or("").to_string();
        }
    }
    let p = p
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_matches('/')
        .to_string();
    if let Some(rest) = p.strip_prefix("lorebooks/") {
        return (rest.to_string(), true);
    }
    let rest = p.strip_prefix("characters/").unwrap_or(&p);
    (rest.to_string(), false)
}

#[derive(Deserialize)]
pub struct ImportReq {
    path: String,
    /// Existing character to overwrite instead of creating a new one.
    id: Option<String>,
}

async fn fetch_bytes(st: &AppState, url: &str) -> AppResult<Option<Vec<u8>>> {
    let res = st.http.get(url).send().await?;
    if !res.status().is_success() {
        return Ok(None);
    }
    Ok(Some(res.bytes().await?.to_vec()))
}

/// Builds a card from chub's `definition` object when the PNG has no card data.
fn from_definition(node: &Value) -> Value {
    let d = &node["definition"];
    let s = |k: &str| d[k].as_str().unwrap_or("").to_string();
    let mut v = json!({
        "name": node["name"].as_str().or(d["name"].as_str()).unwrap_or("Unnamed"),
        "description": s("personality"),
        "personality": s("tavern_personality"),
        "scenario": s("scenario"),
        "first_mes": s("first_message"),
        "mes_example": s("example_dialogs"),
        "creator_notes": s("description"),
        "system_prompt": s("system_prompt"),
        "post_history_instructions": s("post_history_instructions"),
        "alternate_greetings": d["alternate_greetings"].clone(),
        "tags": node["topics"].clone(),
        "creator": node["fullPath"].as_str().and_then(|p| p.split('/').next()).unwrap_or(""),
        "extensions": d["extensions"].clone(),
    });
    if d["embedded_lorebook"].is_object() {
        v["character_book"] = d["embedded_lorebook"].clone();
    }
    card::normalize(&v)
}

pub async fn import(
    State(st): State<AppState>,
    Json(req): Json<ImportReq>,
) -> AppResult<Json<Value>> {
    let (path, is_lorebook) = clean_path(&req.path);
    if path.split('/').count() < 2 || path.contains("..") {
        return Err(AppError::BadRequest(
            "expected a chub path like creator/character".into(),
        ));
    }
    if is_lorebook {
        return import_lorebook(&st, &path).await;
    }

    let meta: Option<Value> = match st
        .http
        .get(format!("{API}/api/characters/{path}?full=true"))
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.ok(),
        _ => None,
    };
    let node = meta
        .as_ref()
        .map(|m| m.get("node").cloned().unwrap_or(m.clone()));

    let mut urls = Vec::new();
    if let Some(u) = node.as_ref().and_then(|n| n["max_res_url"].as_str()) {
        urls.push(u.to_string());
    }
    urls.push(format!("{AVATARS}/{path}/chara_card_v2.png"));

    let mut parsed = None;
    let mut image = None;
    for u in &urls {
        if let Some(bytes) = fetch_bytes(&st, u).await? {
            match parse_card_bytes(&bytes) {
                Ok(p) => {
                    parsed = Some(p);
                    break;
                }
                Err(_) => image = image.or(Some(bytes)),
            }
        }
    }
    let (mut data, avatar) = match (parsed, &node) {
        (Some((d, a)), _) => (d, a),
        (None, Some(n)) if n["definition"].is_object() => {
            let avatar = match image {
                Some(i) => Some(i),
                None => match n["avatar_url"].as_str() {
                    Some(u) => fetch_bytes(&st, u).await?,
                    None => None,
                },
            };
            (from_definition(n), avatar)
        }
        _ => {
            return Err(AppError::Upstream(
                "could not download character from chub.ai".into(),
            ));
        }
    };
    data["chub"] = json!({
        "full_path": path,
        "id": node.as_ref().map(|n| n["id"].clone()).unwrap_or(Value::Null),
        "imported_at": now_ms(),
    });
    match req.id {
        Some(id) => Ok(Json(update_character(&st, id, data, avatar).await?)),
        None => Ok(Json(store_character(&st, data, avatar).await?)),
    }
}

/// Replaces a character's definition, keeping local-only fields.
async fn update_character(
    st: &AppState,
    id: String,
    mut data: Value,
    avatar: Option<Vec<u8>>,
) -> AppResult<Value> {
    st.db
        .run(move |c| {
            let old = db::get_doc(c, "character", &id)?
                .filter(|d| !d.deleted)
                .ok_or(AppError::NotFound)?;
            for k in ["fav", "world_ids", "avatar"] {
                if let Some(v) = old.data.get(k) {
                    data[k] = v.clone();
                }
            }
            if let Some(img) = avatar
                && let Ok(png) = card::ensure_png(&img)
            {
                data["avatar"] = json!(db::put_blob(c, "image/png", &png)?);
            }
            let doc = Doc {
                kind: "character".into(),
                id,
                updated_at: now_ms(),
                deleted: false,
                data,
            };
            db::put_doc(c, &doc)?;
            Ok(json!({"id": doc.id, "updated_at": doc.updated_at, "data": doc.data}))
        })
        .await
}

async fn import_lorebook(st: &AppState, path: &str) -> AppResult<Json<Value>> {
    let meta: Value = st
        .http
        .get(format!("{API}/api/lorebooks/{path}?full=true"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let node = meta.get("node").cloned().unwrap_or(meta);
    let mut book: Option<Value> = None;
    if let Some(pid) = node["id"].as_i64() {
        let url = format!(
            "{API}/api/v4/projects/{pid}/repository/files/raw%252Fsillytavern_raw.json/raw?ref=main"
        );
        if let Ok(r) = st.http.get(url).send().await
            && r.status().is_success()
        {
            book = r
                .json::<Value>()
                .await
                .ok()
                .filter(|b| b.get("entries").is_some());
        }
    }
    let book = book
        .or_else(|| Some(node["definition"]["embedded_lorebook"].clone()).filter(|b| b.is_object()))
        .ok_or_else(|| AppError::Upstream("could not download lorebook from chub.ai".into()))?;
    let name = node["name"]
        .as_str()
        .or(book["name"].as_str())
        .map(String::from)
        .unwrap_or_else(|| path.rsplit('/').next().unwrap_or("Lorebook").to_string());
    let data = json!({"name": name, "source": {"chub": path}, "book": book});
    let id = new_id();
    st.db
        .run(move |c| {
            let doc = Doc {
                kind: "world".into(),
                id,
                updated_at: now_ms(),
                deleted: false,
                data,
            };
            db::put_doc(c, &doc)?;
            Ok(Json(
                json!({"id": doc.id, "kind": "world", "data": doc.data}),
            ))
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::clean_path;

    #[test]
    fn paths() {
        assert_eq!(
            clean_path("https://chub.ai/characters/foo/bar-123?x=1"),
            ("foo/bar-123".into(), false)
        );
        assert_eq!(clean_path("characters/foo/bar"), ("foo/bar".into(), false));
        assert_eq!(clean_path("foo/bar"), ("foo/bar".into(), false));
        assert_eq!(
            clean_path("https://chub.ai/lorebooks/a/b"),
            ("a/b".into(), true)
        );
    }
}

//! Temporary sync codes.
//!
//! A code generated on instance A lets another browser log in to A
//! (`/sync/link`), or lets instance B do a two-way merge with A:
//! B sends its manifest, A replies with newer items and what it wants,
//! then B pushes those back. Last writer wins per document.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::Json;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::AppState;
use crate::auth;
use crate::db::{self, Doc, Message};
use crate::error::{AppError, AppResult};

const CODE_TTL: Duration = Duration::from_secs(15 * 60);
const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

struct CodeState {
    created: Instant,
    exchanged: bool,
}

#[derive(Default)]
pub struct Codes(Mutex<HashMap<String, CodeState>>);

impl Codes {
    fn issue(&self) -> String {
        let bytes = uuid::Uuid::new_v4().into_bytes();
        let raw: String = bytes[..10]
            .iter()
            .map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char)
            .collect();
        let code = format!("{}-{}", &raw[..5], &raw[5..]);
        let mut m = self.0.lock().unwrap();
        m.retain(|_, s| s.created.elapsed() < CODE_TTL);
        m.insert(
            code.clone(),
            CodeState {
                created: Instant::now(),
                exchanged: false,
            },
        );
        code
    }

    fn normalize(code: &str) -> String {
        let c: String = code
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_uppercase();
        if c.len() == 10 {
            format!("{}-{}", &c[..5], &c[5..])
        } else {
            c
        }
    }

    /// Returns true when the code is valid. `consume` removes it.
    fn check(&self, code: &str, consume: bool, mark_exchanged: bool, need_exchanged: bool) -> bool {
        let code = Self::normalize(code);
        let mut m = self.0.lock().unwrap();
        let ok = match m.get_mut(&code) {
            Some(s) if s.created.elapsed() < CODE_TTL && (!need_exchanged || s.exchanged) => {
                if mark_exchanged {
                    s.exchanged = true;
                }
                true
            }
            _ => false,
        };
        if ok && consume {
            m.remove(&code);
        }
        ok
    }
}

pub async fn new_code(State(st): State<AppState>) -> AppResult<Json<Value>> {
    let code = st.sync.issue();
    Ok(Json(
        json!({"code": code, "expires_in": CODE_TTL.as_secs()}),
    ))
}

#[derive(Deserialize)]
pub struct LinkReq {
    code: String,
}

/// Logs a new browser in to this instance using a sync code.
pub async fn link(
    State(st): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<LinkReq>,
) -> AppResult<Response> {
    let ip = auth::client_ip(&headers, peer.ip(), st.cfg.trust_proxy);
    st.limiter.check(ip)?;
    if !st.sync.check(&req.code, true, false, false) {
        st.limiter.fail(ip);
        return Err(AppError::Unauthorized);
    }
    let tok = auth::create_session(&st, "sync-code").await?;
    Ok((
        [(header::SET_COOKIE, auth::session_cookie(&st, &tok))],
        Json(json!({"ok": true})),
    )
        .into_response())
}

#[derive(Serialize, Deserialize, Default)]
struct Manifest {
    docs: Vec<(String, String, i64)>,
    blobs: Vec<String>,
    secrets: Vec<(String, i64)>,
}

#[derive(Serialize, Deserialize)]
struct BlobOut {
    id: String,
    mime: String,
    data: String,
}

#[derive(Serialize, Deserialize, Default)]
struct Bundle {
    docs: Vec<Doc>,
    messages: HashMap<String, Vec<Message>>,
    blobs: Vec<BlobOut>,
    secrets: Vec<(String, String, i64)>,
}

#[derive(Serialize, Deserialize)]
struct ExchangeReq {
    manifest: Manifest,
    include_secrets: bool,
}

#[derive(Serialize, Deserialize)]
struct ExchangeRes {
    bundle: Bundle,
    want_docs: Vec<(String, String)>,
    want_blobs: Vec<String>,
    want_secrets: Vec<String>,
}

fn manifest(c: &Connection, secrets: bool) -> AppResult<Manifest> {
    let docs = c
        .prepare("SELECT kind, id, updated_at FROM docs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    let blobs = c
        .prepare("SELECT id FROM blobs")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let secrets = if secrets {
        c.prepare("SELECT id, updated_at FROM secrets")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?
    } else {
        vec![]
    };
    Ok(Manifest {
        docs,
        blobs,
        secrets,
    })
}

fn bundle(
    c: &Connection,
    docs: &[(String, String)],
    blobs: &[String],
    secrets: &[String],
) -> AppResult<Bundle> {
    let mut b = Bundle::default();
    for (kind, id) in docs {
        if let Some(d) = db::get_doc(c, kind, id)? {
            if kind == "chat" && !d.deleted {
                b.messages.insert(id.clone(), db::get_messages(c, id)?);
            }
            b.docs.push(d);
        }
    }
    for id in blobs {
        if let Some((mime, data)) = db::get_blob(c, id)? {
            b.blobs.push(BlobOut {
                id: id.clone(),
                mime,
                data: B64.encode(data),
            });
        }
    }
    for id in secrets {
        let row: Option<(String, i64)> = c
            .query_row(
                "SELECT value, updated_at FROM secrets WHERE id=?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if let Some((v, t)) = row {
            b.secrets.push((id.clone(), v, t));
        }
    }
    Ok(b)
}

#[derive(Serialize, Default)]
pub struct Stats {
    docs: usize,
    blobs: usize,
    secrets: usize,
}

fn apply(c: &mut Connection, b: Bundle) -> AppResult<Stats> {
    let tx = c.transaction()?;
    let mut stats = Stats::default();
    for d in b.docs {
        if db::check_kind(&d.kind).is_err() {
            continue;
        }
        let local = db::get_doc(&tx, &d.kind, &d.id)?;
        if local.is_some_and(|l| l.updated_at >= d.updated_at) {
            continue;
        }
        db::put_doc(&tx, &d)?;
        if d.kind == "chat" {
            let msgs = b.messages.get(&d.id).cloned().unwrap_or_default();
            db::replace_messages(&tx, &d.id, &msgs)?;
        }
        stats.docs += 1;
    }
    for blob in b.blobs {
        if let Ok(data) = B64.decode(blob.data) {
            tx.execute(
                "INSERT OR IGNORE INTO blobs(id,mime,data,created_at) VALUES(?1,?2,?3,?4)",
                params![blob.id, blob.mime, data, db::now_ms()],
            )?;
            stats.blobs += 1;
        }
    }
    for (id, v, t) in b.secrets {
        tx.execute(
            "INSERT INTO secrets(id,value,updated_at) VALUES(?1,?2,?3)
             ON CONFLICT(id) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at
             WHERE excluded.updated_at > secrets.updated_at",
            params![id, v, t],
        )?;
        stats.secrets += 1;
    }
    tx.commit()?;
    Ok(stats)
}

/// Compares a remote manifest with local data.
/// Returns (docs to send, docs to request, blobs to send, blobs to request, secrets to send, secrets to request).
#[allow(clippy::type_complexity)]
fn diff(
    local: &Manifest,
    remote: &Manifest,
) -> (
    Vec<(String, String)>,
    Vec<(String, String)>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
) {
    let rd: HashMap<(&str, &str), i64> = remote
        .docs
        .iter()
        .map(|(k, i, t)| ((k.as_str(), i.as_str()), *t))
        .collect();
    let ld: HashMap<(&str, &str), i64> = local
        .docs
        .iter()
        .map(|(k, i, t)| ((k.as_str(), i.as_str()), *t))
        .collect();
    let mut send = vec![];
    let mut want = vec![];
    for (&(k, i), &t) in &ld {
        match rd.get(&(k, i)) {
            Some(&rt) if rt >= t => {}
            _ => send.push((k.to_string(), i.to_string())),
        }
    }
    for (&(k, i), &t) in &rd {
        match ld.get(&(k, i)) {
            Some(&lt) if lt >= t => {}
            _ => want.push((k.to_string(), i.to_string())),
        }
    }
    let rb: HashSet<&String> = remote.blobs.iter().collect();
    let lb: HashSet<&String> = local.blobs.iter().collect();
    let send_b = local
        .blobs
        .iter()
        .filter(|b| !rb.contains(b))
        .cloned()
        .collect();
    let want_b = remote
        .blobs
        .iter()
        .filter(|b| !lb.contains(b))
        .cloned()
        .collect();
    let rs: HashMap<&String, i64> = remote.secrets.iter().map(|(i, t)| (i, *t)).collect();
    let ls: HashMap<&String, i64> = local.secrets.iter().map(|(i, t)| (i, *t)).collect();
    let send_s = local
        .secrets
        .iter()
        .filter(|(i, t)| rs.get(i).is_none_or(|rt| rt < t))
        .map(|(i, _)| i.clone())
        .collect();
    let want_s = remote
        .secrets
        .iter()
        .filter(|(i, t)| ls.get(i).is_none_or(|lt| lt < t))
        .map(|(i, _)| i.clone())
        .collect();
    (send, want, send_b, want_b, send_s, want_s)
}

fn gz(v: &impl Serialize) -> AppResult<Vec<u8>> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    e.write_all(&serde_json::to_vec(v)?)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    e.finish().map_err(|e| AppError::Internal(e.to_string()))
}

fn ungz<T: for<'a> Deserialize<'a>>(b: &[u8]) -> AppResult<T> {
    let mut s = Vec::new();
    flate2::read::GzDecoder::new(b)
        .read_to_end(&mut s)
        .map_err(|e| AppError::BadRequest(format!("bad sync payload: {e}")))?;
    Ok(serde_json::from_slice(&s)?)
}

fn gz_response(b: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, "application/octet-stream")], b).into_response()
}

fn guard(st: &AppState, peer: SocketAddr, headers: &HeaderMap, ok: bool) -> AppResult<()> {
    let ip = auth::client_ip(headers, peer.ip(), st.cfg.trust_proxy);
    st.limiter.check(ip)?;
    if !ok {
        st.limiter.fail(ip);
        return Err(AppError::Unauthorized);
    }
    Ok(())
}

pub async fn remote_exchange(
    State(st): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(code): Path<String>,
    body: Bytes,
) -> AppResult<Response> {
    guard(
        &st,
        peer,
        &headers,
        st.sync.check(&code, false, true, false),
    )?;
    let req: ExchangeReq = ungz(&body)?;
    let res = st
        .db
        .run(move |c| {
            let local = manifest(c, req.include_secrets)?;
            let (send, want, send_b, want_b, send_s, want_s) = diff(&local, &req.manifest);
            Ok(ExchangeRes {
                bundle: bundle(c, &send, &send_b, &send_s)?,
                want_docs: want,
                want_blobs: want_b,
                want_secrets: want_s,
            })
        })
        .await?;
    Ok(gz_response(gz(&res)?))
}

pub async fn remote_push(
    State(st): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(code): Path<String>,
    body: Bytes,
) -> AppResult<Json<Stats>> {
    guard(&st, peer, &headers, st.sync.check(&code, true, false, true))?;
    let b: Bundle = ungz(&body)?;
    Ok(Json(st.db.run(move |c| apply(c, b)).await?))
}

#[derive(Deserialize)]
pub struct RunReq {
    url: String,
    code: String,
    #[serde(default)]
    include_secrets: bool,
}

/// Two-way merge with another instance that issued `code`.
pub async fn run(State(st): State<AppState>, Json(req): Json<RunReq>) -> AppResult<Json<Value>> {
    let base = req.url.trim().trim_end_matches('/').to_string();
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err(AppError::BadRequest(
            "remote URL must start with http:// or https://".into(),
        ));
    }
    let code = Codes::normalize(&req.code);
    let inc = req.include_secrets;
    let local = st.db.run(move |c| manifest(c, inc)).await?;
    let body = gz(&ExchangeReq {
        manifest: local,
        include_secrets: inc,
    })?;
    let res = st
        .http
        .post(format!("{base}/api/sync/remote/exchange/{code}"))
        .body(body)
        .timeout(Duration::from_secs(600))
        .send()
        .await?;
    if !res.status().is_success() {
        let s = res.status();
        return Err(AppError::Upstream(if s.as_u16() == 401 {
            "remote rejected the code (wrong or expired)".into()
        } else {
            format!("remote returned {s}")
        }));
    }
    let ex: ExchangeRes = ungz(&res.bytes().await?)?;
    let (want_docs, want_blobs, want_secrets) = (ex.want_docs, ex.want_blobs, ex.want_secrets);
    let (pulled, outgoing) = st
        .db
        .run(move |c| {
            let out = bundle(c, &want_docs, &want_blobs, &want_secrets)?;
            Ok((apply(c, ex.bundle)?, out))
        })
        .await?;
    let res = st
        .http
        .post(format!("{base}/api/sync/remote/push/{code}"))
        .body(gz(&outgoing)?)
        .timeout(Duration::from_secs(600))
        .send()
        .await?;
    if !res.status().is_success() {
        return Err(AppError::Upstream(format!(
            "push failed: remote returned {}",
            res.status()
        )));
    }
    let pushed: Value = res.json().await?;
    Ok(Json(json!({"pulled": pulled, "pushed": pushed})))
}

pub async fn backup(State(st): State<AppState>) -> AppResult<Response> {
    let data = st
        .db
        .run(|c| {
            let m = manifest(c, false)?;
            let docs: Vec<_> = m.docs.into_iter().map(|(k, i, _)| (k, i)).collect();
            bundle(c, &docs, &m.blobs, &[])
        })
        .await?;
    let name = format!(
        "attachment; filename=\"stnext-backup-{}.json.gz\"",
        db::now_ms() / 1000
    );
    Ok((
        [
            (header::CONTENT_TYPE, "application/gzip".to_string()),
            (header::CONTENT_DISPOSITION, name),
        ],
        gz(&data)?,
    )
        .into_response())
}

pub async fn restore(State(st): State<AppState>, body: Bytes) -> AppResult<Json<Stats>> {
    let b: Bundle = ungz(&body)?;
    Ok(Json(st.db.run(move |c| apply(c, b)).await?))
}

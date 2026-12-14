use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use axum::Json;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use rusqlite::params;
use serde::Deserialize;
use serde_json::json;

use crate::AppState;
use crate::db::{self, now_ms};
use crate::error::{AppError, AppResult};

pub const COOKIE: &str = "stn_session";
const SESSION_TTL_MS: i64 = 1000 * 60 * 60 * 24 * 60;

/// Per-IP failure counter used for login and sync-code attempts.
#[derive(Default)]
pub struct Limiter(Mutex<HashMap<IpAddr, (u32, Instant)>>);

impl Limiter {
    pub fn check(&self, ip: IpAddr) -> AppResult<()> {
        let map = self.0.lock().unwrap();
        if let Some((n, t)) = map.get(&ip)
            && *n >= 10
            && t.elapsed() < Duration::from_secs(600)
        {
            return Err(AppError::TooMany);
        }
        Ok(())
    }
    pub fn fail(&self, ip: IpAddr) {
        let mut map = self.0.lock().unwrap();
        let e = map.entry(ip).or_insert((0, Instant::now()));
        if e.1.elapsed() > Duration::from_secs(600) {
            *e = (0, Instant::now());
        }
        e.0 += 1;
    }
}

pub fn random_token(bytes: usize) -> String {
    let mut out = Vec::with_capacity(bytes);
    while out.len() < bytes {
        out.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    }
    out.truncate(bytes);
    hex::encode(out)
}

pub fn hash_password(pw: &str) -> AppResult<String> {
    let salt = SaltString::encode_b64(&uuid::Uuid::new_v4().into_bytes())
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Argon2::default()
        .hash_password(pw.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(e.to_string()))?
        .to_string())
}

fn verify_password(pw: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .map(|h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok())
        .unwrap_or(false)
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';').find_map(|p| {
        let (k, v) = p.trim().split_once('=')?;
        (k == COOKIE).then(|| v.to_string())
    })
}

pub fn client_ip(headers: &HeaderMap, peer: IpAddr, trust_proxy: bool) -> IpAddr {
    if trust_proxy
        && let Some(ip) = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.trim().parse().ok())
    {
        return ip;
    }
    peer
}

pub async fn password_hash(state: &AppState) -> AppResult<Option<String>> {
    if let Some(h) = &state.cfg.password_hash {
        return Ok(Some(h.clone()));
    }
    state.db.run(|c| db::get_meta(c, "password_hash")).await
}

pub async fn session_valid(state: &AppState, headers: &HeaderMap) -> AppResult<bool> {
    let Some(tok) = cookie_token(headers) else {
        return Ok(false);
    };
    state
        .db
        .run(move |c| {
            let now = now_ms();
            let n = c.execute(
                "UPDATE sessions SET last_seen=?2 WHERE token=?1 AND last_seen > ?3",
                params![tok, now, now - SESSION_TTL_MS],
            )?;
            Ok(n > 0)
        })
        .await
}

pub async fn create_session(state: &AppState, label: &str) -> AppResult<String> {
    let tok = random_token(32);
    let t = tok.clone();
    let label = label.to_string();
    state
        .db
        .run(move |c| {
            let now = now_ms();
            c.execute(
                "INSERT INTO sessions(token,created_at,last_seen,label) VALUES(?1,?2,?2,?3)",
                params![t, now, label],
            )?;
            c.execute(
                "DELETE FROM sessions WHERE last_seen < ?1",
                params![now - SESSION_TTL_MS],
            )?;
            Ok(())
        })
        .await?;
    Ok(tok)
}

pub fn session_cookie(state: &AppState, token: &str) -> String {
    let secure = if state.cfg.secure_cookies {
        "; Secure"
    } else {
        ""
    };
    format!(
        "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{secure}",
        SESSION_TTL_MS / 1000
    )
}

/// Rejects unauthenticated API calls unless auth is disabled.
pub async fn require_auth(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if state.cfg.no_auth {
        return next.run(req).await;
    }
    match session_valid(&state, req.headers()).await {
        Ok(true) => next.run(req).await,
        Ok(false) => AppError::Unauthorized.into_response(),
        Err(e) => e.into_response(),
    }
}

pub async fn status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let has_pw = password_hash(&state).await?.is_some();
    let authed = state.cfg.no_auth || session_valid(&state, &headers).await?;
    Ok(Json(json!({
        "auth_required": !state.cfg.no_auth,
        "setup_needed": !state.cfg.no_auth && !has_pw,
        "authenticated": authed,
        "version": env!("CARGO_PKG_VERSION"),
    })))
}

#[derive(Deserialize)]
pub struct LoginReq {
    password: String,
}

pub async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<LoginReq>,
) -> AppResult<Response> {
    let ip = client_ip(&headers, peer.ip(), state.cfg.trust_proxy);
    state.limiter.check(ip)?;
    let hash = password_hash(&state).await?;
    let ok = match hash {
        Some(h) => {
            let pw = req.password.clone();
            tokio::task::spawn_blocking(move || verify_password(&pw, &h))
                .await
                .unwrap_or(false)
        }
        None => {
            // First run: the first password submitted becomes the password.
            if req.password.len() < 6 {
                return Err(AppError::BadRequest(
                    "password must be at least 6 characters".into(),
                ));
            }
            let h = hash_password(&req.password)?;
            state
                .db
                .run(move |c| db::set_meta(c, "password_hash", &h))
                .await?;
            true
        }
    };
    if !ok {
        state.limiter.fail(ip);
        return Err(AppError::Unauthorized);
    }
    let tok = create_session(&state, "password").await?;
    Ok((
        [(header::SET_COOKIE, session_cookie(&state, &tok))],
        Json(json!({"ok": true})),
    )
        .into_response())
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    if let Some(tok) = cookie_token(&headers) {
        state
            .db
            .run(move |c| Ok(c.execute("DELETE FROM sessions WHERE token=?1", params![tok])?))
            .await?;
    }
    Ok((
        [(header::SET_COOKIE, format!("{COOKIE}=; Path=/; Max-Age=0"))],
        Json(json!({"ok": true})),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct ChangePw {
    current: String,
    new: String,
}

pub async fn change_password(
    State(state): State<AppState>,
    Json(req): Json<ChangePw>,
) -> AppResult<Json<serde_json::Value>> {
    if state.cfg.password_hash.is_some() {
        return Err(AppError::BadRequest(
            "password is set by STN_PASSWORD env var".into(),
        ));
    }
    if req.new.len() < 6 {
        return Err(AppError::BadRequest(
            "password must be at least 6 characters".into(),
        ));
    }
    if let Some(h) = password_hash(&state).await?
        && !verify_password(&req.current, &h)
    {
        return Err(AppError::Unauthorized);
    }
    let h = hash_password(&req.new)?;
    state
        .db
        .run(move |c| {
            db::set_meta(c, "password_hash", &h)?;
            c.execute("DELETE FROM sessions", [])?;
            Ok(())
        })
        .await?;
    Ok(Json(json!({"ok": true})))
}

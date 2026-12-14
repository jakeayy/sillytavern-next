//! LLM proxy. Normalizes OpenAI-compatible, Anthropic and text-completion
//! backends into one SSE stream of small JSON events:
//! `{"d":text}` delta, `{"r":text}` reasoning, `{"u":usage}`, `{"f":finish_reason}`, `{"e":error}`.

use std::convert::Infallible;

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use futures_util::{Stream, StreamExt};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::AppState;
use crate::db;
use crate::error::{AppError, AppResult};

struct Conn {
    kind: String,
    base: String,
    model: String,
    key: Option<String>,
    headers: Map<String, Value>,
    extra_body: Map<String, Value>,
    usage_in_stream: bool,
}

async fn load_conn(st: &AppState, id: String) -> AppResult<Conn> {
    let (doc, key) = st
        .db
        .run(move |c| {
            let d = db::get_doc(c, "connection", &id)?
                .filter(|d| !d.deleted)
                .ok_or(AppError::NotFound)?;
            let k = db::get_secret(c, &id)?;
            Ok((d, k))
        })
        .await?;
    let d = doc.data;
    let obj = |k: &str| {
        d.get(k)
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default()
    };
    Ok(Conn {
        kind: d["type"].as_str().unwrap_or("openai").to_string(),
        base: d["base_url"]
            .as_str()
            .unwrap_or("")
            .trim()
            .trim_end_matches('/')
            .to_string(),
        model: d["model"].as_str().unwrap_or("").to_string(),
        key,
        headers: obj("headers"),
        extra_body: obj("extra_body"),
        usage_in_stream: d["usage_in_stream"].as_bool().unwrap_or(true),
    })
}

impl Conn {
    fn url(&self, path: &str) -> String {
        if self.kind == "anthropic" && !self.base.ends_with("/v1") {
            format!("{}/v1{path}", self.base)
        } else {
            format!("{}{path}", self.base)
        }
    }

    fn request(
        &self,
        http: &reqwest::Client,
        method: reqwest::Method,
        path: &str,
    ) -> AppResult<reqwest::RequestBuilder> {
        if self.base.is_empty() {
            return Err(AppError::BadRequest("connection has no base URL".into()));
        }
        let mut r = http.request(method, self.url(path));
        if let Some(k) = &self.key {
            r = if self.kind == "anthropic" {
                r.header("x-api-key", k)
            } else {
                r.bearer_auth(k)
            };
        }
        if self.kind == "anthropic" {
            r = r.header("anthropic-version", "2023-06-01");
        }
        for (k, v) in &self.headers {
            if let Some(v) = v.as_str() {
                r = r.header(k, v);
            }
        }
        Ok(r)
    }
}

pub async fn models(State(st): State<AppState>, Path(id): Path<String>) -> AppResult<Json<Value>> {
    let conn = load_conn(&st, id).await?;
    let res = conn
        .request(&st.http, reqwest::Method::GET, "/models")?
        .send()
        .await?;
    let status = res.status();
    let body: Value = res.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        return Err(AppError::Upstream(format!("{status}: {}", body)));
    }
    let list = body
        .get("data")
        .or(body.get("models"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let ids: Vec<Value> = list
        .iter()
        .filter_map(|m| m.get("id").or(m.get("name")).cloned())
        .collect();
    Ok(Json(json!(ids)))
}

#[derive(Deserialize)]
pub struct GenReq {
    connection_id: String,
    #[serde(default)]
    messages: Vec<Value>,
    #[serde(default)]
    prompt: Option<String>,
    #[serde(default)]
    params: Map<String, Value>,
    #[serde(default = "yes")]
    stream: bool,
}

fn yes() -> bool {
    true
}

fn put(body: &mut Map<String, Value>, k: &str, v: Option<&Value>) {
    if let Some(v) = v.filter(|v| !v.is_null()) {
        body.insert(k.to_string(), v.clone());
    }
}

const SAMPLERS: &[&str] = &[
    "temperature",
    "top_p",
    "top_k",
    "min_p",
    "top_a",
    "frequency_penalty",
    "presence_penalty",
    "repetition_penalty",
    "seed",
    "reasoning_effort",
];

fn build_openai(conn: &Conn, req: &GenReq, text: bool) -> Map<String, Value> {
    let mut b = Map::new();
    b.insert("model".into(), json!(conn.model));
    if text {
        b.insert(
            "prompt".into(),
            json!(req.prompt.clone().unwrap_or_default()),
        );
    } else {
        b.insert("messages".into(), json!(req.messages));
    }
    put(&mut b, "max_tokens", req.params.get("max_tokens"));
    for k in SAMPLERS {
        put(&mut b, k, req.params.get(*k));
    }
    if let Some(stop) = req.params.get("stop").and_then(|s| s.as_array()) {
        // OpenAI caps stop sequences at 4; the client enforces the rest locally.
        let stop: Vec<Value> = stop
            .iter()
            .filter(|s| s.as_str().is_some_and(|s| !s.is_empty()))
            .take(4)
            .cloned()
            .collect();
        if !stop.is_empty() {
            b.insert("stop".into(), json!(stop));
        }
    }
    b.insert("stream".into(), json!(req.stream));
    if req.stream && conn.usage_in_stream {
        b.insert("stream_options".into(), json!({"include_usage": true}));
    }
    merge_extra(&mut b, conn, req);
    b
}

fn merge_extra(b: &mut Map<String, Value>, conn: &Conn, req: &GenReq) {
    for (k, v) in &conn.extra_body {
        b.insert(k.clone(), v.clone());
    }
    if let Some(extra) = req.params.get("extra").and_then(|e| e.as_object()) {
        for (k, v) in extra {
            b.insert(k.clone(), v.clone());
        }
    }
}

fn build_anthropic(conn: &Conn, req: &GenReq) -> Map<String, Value> {
    let mut system = String::new();
    let mut msgs: Vec<Value> = Vec::new();
    for m in &req.messages {
        let role = m["role"].as_str().unwrap_or("user");
        let content = m["content"].as_str().unwrap_or("");
        if role == "system" && msgs.is_empty() {
            if !system.is_empty() {
                system.push_str("\n\n");
            }
            system.push_str(content);
            continue;
        }
        let role = if role == "assistant" {
            "assistant"
        } else {
            "user"
        };
        let content = if m["role"] == "system" {
            format!("[System: {content}]")
        } else {
            content.to_string()
        };
        // Anthropic requires alternating roles.
        if let Some(last) = msgs.last_mut().filter(|l| l["role"] == role) {
            let joined = format!("{}\n\n{}", last["content"].as_str().unwrap_or(""), content);
            last["content"] = json!(joined);
        } else {
            msgs.push(json!({"role": role, "content": content}));
        }
    }
    if msgs.first().map(|m| m["role"] != "user").unwrap_or(true) {
        msgs.insert(0, json!({"role": "user", "content": "[Start]"}));
    }
    if let Some(last) = msgs.last_mut().filter(|l| l["role"] == "assistant") {
        // A trailing assistant turn is a prefill and must not end with whitespace.
        let t = last["content"]
            .as_str()
            .unwrap_or("")
            .trim_end()
            .to_string();
        last["content"] = json!(t);
    }
    let mut b = Map::new();
    b.insert("model".into(), json!(conn.model));
    b.insert("messages".into(), json!(msgs));
    if !system.is_empty() {
        b.insert("system".into(), json!(system));
    }
    b.insert(
        "max_tokens".into(),
        req.params
            .get("max_tokens")
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or(json!(1024)),
    );
    let thinking = req
        .params
        .get("thinking_budget")
        .and_then(|v| v.as_u64())
        .filter(|v| *v > 0);
    if let Some(budget) = thinking {
        b.insert(
            "thinking".into(),
            json!({"type": "enabled", "budget_tokens": budget}),
        );
        let max = b["max_tokens"].as_u64().unwrap_or(1024);
        b.insert("max_tokens".into(), json!(max + budget));
    } else {
        for k in ["temperature", "top_p", "top_k"] {
            put(&mut b, k, req.params.get(k));
        }
    }
    if let Some(stop) = req.params.get("stop").and_then(|s| s.as_array()) {
        let stop: Vec<Value> = stop
            .iter()
            .filter(|s| s.as_str().is_some_and(|s| !s.trim().is_empty()))
            .cloned()
            .collect();
        if !stop.is_empty() {
            b.insert("stop_sequences".into(), json!(stop));
        }
    }
    b.insert("stream".into(), json!(req.stream));
    merge_extra(&mut b, conn, req);
    b
}

fn ev(v: Value) -> Bytes {
    Bytes::from(format!("data: {v}\n\n"))
}

/// Maps one upstream SSE `data:` payload to normalized events.
fn translate(kind: &str, data: &Value, out: &mut Vec<Value>) {
    if let Some(err) = data.get("error") {
        out.push(json!({"e": err.get("message").cloned().unwrap_or(err.clone())}));
        return;
    }
    if kind == "anthropic" {
        match data["type"].as_str().unwrap_or("") {
            "content_block_delta" => {
                let d = &data["delta"];
                if let Some(t) = d["text"].as_str() {
                    out.push(json!({"d": t}));
                } else if let Some(t) = d["thinking"].as_str() {
                    out.push(json!({"r": t}));
                }
            }
            "message_start" => {
                if let Some(u) = data["message"].get("usage") {
                    out.push(json!({"u": {
                        "prompt_tokens": u["input_tokens"],
                        "cached_tokens": u["cache_read_input_tokens"],
                    }}));
                }
            }
            "message_delta" => {
                if let Some(u) = data.get("usage") {
                    out.push(json!({"u": {"completion_tokens": u["output_tokens"]}}));
                }
                if let Some(r) = data["delta"]["stop_reason"].as_str() {
                    let r = if r == "max_tokens" { "length" } else { r };
                    out.push(json!({"f": r}));
                }
            }
            _ => {}
        }
        return;
    }
    if let Some(u) = data.get("usage").filter(|u| u.is_object()) {
        out.push(json!({"u": normalize_usage(u)}));
    }
    if let Some(ch) = data["choices"].get(0) {
        let delta = ch.get("delta").unwrap_or(ch);
        for k in ["reasoning_content", "reasoning"] {
            if let Some(t) = delta[k].as_str().filter(|t| !t.is_empty()) {
                out.push(json!({"r": t}));
            }
        }
        let text = delta["content"].as_str().or(ch["text"].as_str());
        if let Some(t) = text.filter(|t| !t.is_empty()) {
            out.push(json!({"d": t}));
        }
        if let Some(f) = ch["finish_reason"].as_str() {
            out.push(json!({"f": f}));
        }
    }
}

fn normalize_usage(u: &Value) -> Value {
    json!({
        "prompt_tokens": u["prompt_tokens"],
        "completion_tokens": u["completion_tokens"],
        "cached_tokens": u["prompt_tokens_details"]["cached_tokens"].as_u64()
            .or(u["prompt_cache_hit_tokens"].as_u64()),
        "reasoning_tokens": u["completion_tokens_details"]["reasoning_tokens"],
    })
}

/// Splits an upstream byte stream into SSE `data:` payloads and translates them.
fn sse_stream(
    kind: String,
    upstream: impl Stream<Item = reqwest::Result<Bytes>> + Send + 'static,
) -> impl Stream<Item = Result<Bytes, Infallible>> + Send + 'static {
    let state = (Box::pin(upstream), Vec::<u8>::new(), false);
    futures_util::stream::unfold(state, move |(mut up, mut buf, mut done)| {
        let kind = kind.clone();
        async move {
            if done {
                return None;
            }
            loop {
                if let Some(pos) = buf.windows(2).position(|w| w == b"\n\n") {
                    let block: Vec<u8> = buf.drain(..pos + 2).collect();
                    let text = String::from_utf8_lossy(&block).replace('\r', "");
                    let mut events = Vec::new();
                    for line in text.lines() {
                        let Some(payload) = line.strip_prefix("data:") else {
                            continue;
                        };
                        let payload = payload.trim();
                        if payload == "[DONE]" || payload.is_empty() {
                            continue;
                        }
                        if let Ok(v) = serde_json::from_str::<Value>(payload) {
                            translate(&kind, &v, &mut events);
                        }
                    }
                    if events.is_empty() {
                        continue;
                    }
                    let out: Vec<u8> = events.into_iter().flat_map(|e| ev(e).to_vec()).collect();
                    return Some((Ok(Bytes::from(out)), (up, buf, done)));
                }
                // Normalize CRLF framing so the "\n\n" search works.
                match up.next().await {
                    Some(Ok(chunk)) => {
                        buf.extend(chunk.iter().filter(|&&b| b != b'\r'));
                    }
                    Some(Err(e)) => {
                        done = true;
                        return Some((Ok(ev(json!({"e": e.to_string()}))), (up, buf, done)));
                    }
                    None => {
                        done = true;
                        return Some((Ok(ev(json!({"done": true}))), (up, buf, done)));
                    }
                }
            }
        }
    })
}

pub async fn generate(State(st): State<AppState>, Json(req): Json<GenReq>) -> AppResult<Response> {
    let conn = load_conn(&st, req.connection_id.clone()).await?;
    let (path, body) = match conn.kind.as_str() {
        "anthropic" => ("/messages", build_anthropic(&conn, &req)),
        "openai-text" => ("/completions", build_openai(&conn, &req, true)),
        _ => ("/chat/completions", build_openai(&conn, &req, false)),
    };
    let res = conn
        .request(&st.http, reqwest::Method::POST, path)?
        .json(&body)
        .send()
        .await?;
    let status = res.status();
    if !status.is_success() {
        let text = res.text().await.unwrap_or_default();
        let msg = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| {
                v["error"]["message"]
                    .as_str()
                    .or(v["error"].as_str())
                    .or(v["message"].as_str())
                    .map(String::from)
            })
            .unwrap_or(text);
        return Err(AppError::Upstream(format!(
            "{status}: {}",
            msg.chars().take(2000).collect::<String>()
        )));
    }
    if !req.stream {
        let v: Value = res.json().await?;
        let mut events = Vec::new();
        if conn.kind == "anthropic" {
            let mut text = String::new();
            let mut reasoning = String::new();
            for block in v["content"].as_array().cloned().unwrap_or_default() {
                text.push_str(block["text"].as_str().unwrap_or(""));
                reasoning.push_str(block["thinking"].as_str().unwrap_or(""));
            }
            let f = v["stop_reason"]
                .as_str()
                .map(|r| if r == "max_tokens" { "length" } else { r });
            return Ok(Json(json!({
                "text": text, "reasoning": reasoning, "finish_reason": f,
                "usage": {"prompt_tokens": v["usage"]["input_tokens"], "completion_tokens": v["usage"]["output_tokens"],
                          "cached_tokens": v["usage"]["cache_read_input_tokens"]},
            }))
            .into_response());
        }
        let ch = &v["choices"][0];
        translate(
            &conn.kind,
            &json!({"choices": [{"delta": ch["message"], "text": ch["text"], "finish_reason": ch["finish_reason"]}]}),
            &mut events,
        );
        let mut text = String::new();
        let mut reasoning = String::new();
        for e in &events {
            text.push_str(e["d"].as_str().unwrap_or(""));
            reasoning.push_str(e["r"].as_str().unwrap_or(""));
        }
        return Ok(Json(json!({
            "text": text, "reasoning": reasoning, "finish_reason": ch["finish_reason"],
            "usage": v.get("usage").map(normalize_usage),
        }))
        .into_response());
    }
    let stream = sse_stream(conn.kind.clone(), res.bytes_stream());
    Ok((
        [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ],
        Body::from_stream(stream),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openai_delta() {
        let mut out = vec![];
        translate(
            "openai",
            &json!({"choices":[{"delta":{"content":"hi","reasoning_content":"th"},"finish_reason":null}]}),
            &mut out,
        );
        assert_eq!(out, vec![json!({"r":"th"}), json!({"d":"hi"})]);
    }

    #[test]
    fn anthropic_roles() {
        let conn = Conn {
            kind: "anthropic".into(),
            base: "x".into(),
            model: "m".into(),
            key: None,
            headers: Map::new(),
            extra_body: Map::new(),
            usage_in_stream: true,
        };
        let req = GenReq {
            connection_id: "".into(),
            prompt: None,
            params: Map::new(),
            stream: true,
            messages: vec![
                json!({"role":"system","content":"sys"}),
                json!({"role":"assistant","content":"hello"}),
                json!({"role":"user","content":"a"}),
                json!({"role":"user","content":"b"}),
                json!({"role":"assistant","content":"pre "}),
            ],
        };
        let b = build_anthropic(&conn, &req);
        assert_eq!(b["system"], "sys");
        let m = b["messages"].as_array().unwrap();
        assert_eq!(m[0]["role"], "user");
        assert_eq!(m[2]["content"], "a\n\nb");
        assert_eq!(m[3]["content"], "pre");
    }
}

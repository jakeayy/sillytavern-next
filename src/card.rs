//! Character card (TavernAI V1/V2/V3) parsing and PNG embedding.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};

const PNG_SIG: &[u8] = b"\x89PNG\r\n\x1a\n";

struct Chunk<'a> {
    kind: [u8; 4],
    data: &'a [u8],
}

fn chunks(png: &[u8]) -> anyhow::Result<Vec<Chunk<'_>>> {
    if !png.starts_with(PNG_SIG) {
        anyhow::bail!("not a PNG file");
    }
    let mut out = Vec::new();
    let mut i = 8;
    while i + 12 <= png.len() {
        let len = u32::from_be_bytes(png[i..i + 4].try_into()?) as usize;
        let kind: [u8; 4] = png[i + 4..i + 8].try_into()?;
        let end = i + 8 + len;
        if end + 4 > png.len() {
            anyhow::bail!("truncated PNG");
        }
        out.push(Chunk {
            kind,
            data: &png[i + 8..end],
        });
        i = end + 4;
        if &kind == b"IEND" {
            break;
        }
    }
    Ok(out)
}

fn text_chunks(png: &[u8]) -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    for c in chunks(png)? {
        if &c.kind == b"tEXt" {
            if let Some(p) = c.data.iter().position(|&b| b == 0) {
                let key = String::from_utf8_lossy(&c.data[..p]).to_string();
                out.push((key, c.data[p + 1..].to_vec()));
            }
        } else if &c.kind == b"iTXt" {
            // keyword\0 compression_flag compression_method lang\0 translated\0 text
            let d = c.data;
            if let Some(p) = d.iter().position(|&b| b == 0) {
                let key = String::from_utf8_lossy(&d[..p]).to_string();
                let rest = &d[p + 1..];
                if rest.len() >= 2 && rest[0] == 0 {
                    let rest = &rest[2..];
                    let mut parts = rest.splitn(3, |&b| b == 0);
                    let _lang = parts.next();
                    let _tr = parts.next();
                    if let Some(text) = parts.next() {
                        out.push((key, text.to_vec()));
                    }
                }
            }
        }
    }
    Ok(out)
}

fn decode_payload(raw: &[u8]) -> anyhow::Result<Value> {
    let s = String::from_utf8_lossy(raw);
    let s = s.trim();
    if let Ok(bytes) = B64.decode(s.as_bytes())
        && let Ok(v) = serde_json::from_slice(&bytes)
    {
        return Ok(v);
    }
    Ok(serde_json::from_str(s)?)
}

/// Extracts the raw card JSON from a PNG, preferring V3.
pub fn read_png_card(png: &[u8]) -> anyhow::Result<Value> {
    let texts = text_chunks(png)?;
    for key in ["ccv3", "chara"] {
        if let Some((_, raw)) = texts.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))
            && let Ok(v) = decode_payload(raw)
        {
            return Ok(v);
        }
    }
    anyhow::bail!("PNG has no character data")
}

fn s(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string()
}

/// Converts any card version into the internal character data shape.
pub fn normalize(card: &Value) -> Value {
    let spec = card.get("spec").and_then(|x| x.as_str()).unwrap_or("");
    let d = if spec.starts_with("chara_card_v") {
        card.get("data").cloned().unwrap_or(json!({}))
    } else if card.get("data").map(|x| x.is_object()).unwrap_or(false)
        && card["data"].get("name").is_some()
    {
        card["data"].clone()
    } else {
        card.clone()
    };
    let arr = |k: &str| {
        d.get(k)
            .filter(|x| x.is_array())
            .cloned()
            .unwrap_or(json!([]))
    };
    let mut out = json!({
        "name": s(&d, "name").trim(),
        "description": s(&d, "description"),
        "personality": s(&d, "personality"),
        "scenario": s(&d, "scenario"),
        "first_mes": s(&d, "first_mes"),
        "mes_example": s(&d, "mes_example"),
        "creator_notes": if d.get("creator_notes").is_some() { s(&d, "creator_notes") } else { s(&d, "creatorcomment") },
        "system_prompt": s(&d, "system_prompt"),
        "post_history_instructions": s(&d, "post_history_instructions"),
        "alternate_greetings": arr("alternate_greetings"),
        "tags": arr("tags"),
        "creator": s(&d, "creator"),
        "character_version": s(&d, "character_version"),
        "extensions": d.get("extensions").filter(|x| x.is_object()).cloned().unwrap_or(json!({})),
    });
    if let Some(book) = d.get("character_book").filter(|x| x.is_object()) {
        out["character_book"] = book.clone();
    }
    if out["name"].as_str().unwrap_or("").is_empty() {
        out["name"] = json!("Unnamed");
    }
    out
}

/// Builds a V2 card JSON from internal character data.
pub fn to_v2(data: &Value) -> Value {
    let mut d = json!({});
    for k in [
        "name",
        "description",
        "personality",
        "scenario",
        "first_mes",
        "mes_example",
        "creator_notes",
        "system_prompt",
        "post_history_instructions",
        "alternate_greetings",
        "tags",
        "creator",
        "character_version",
        "extensions",
        "character_book",
    ] {
        if let Some(v) = data.get(k) {
            d[k] = v.clone();
        }
    }
    if d.get("extensions").is_none() {
        d["extensions"] = json!({});
    }
    json!({
        "spec": "chara_card_v2",
        "spec_version": "2.0",
        "name": s(data, "name"),
        "description": s(data, "description"),
        "personality": s(data, "personality"),
        "scenario": s(data, "scenario"),
        "first_mes": s(data, "first_mes"),
        "mes_example": s(data, "mes_example"),
        "creatorcomment": s(data, "creator_notes"),
        "tags": data.get("tags").cloned().unwrap_or(json!([])),
        "data": d,
    })
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut h = crc32fast::Hasher::new();
    h.update(kind);
    h.update(data);
    out.extend_from_slice(&h.finalize().to_be_bytes());
}

/// Converts arbitrary image bytes to PNG.
pub fn ensure_png(img: &[u8]) -> anyhow::Result<Vec<u8>> {
    if img.starts_with(PNG_SIG) {
        return Ok(img.to_vec());
    }
    let im = image::load_from_memory(img)?;
    let mut out = std::io::Cursor::new(Vec::new());
    im.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

/// Embeds card data (V2 "chara" + V3 "ccv3") into a PNG, replacing existing card chunks.
pub fn write_png_card(png: &[u8], data: &Value) -> anyhow::Result<Vec<u8>> {
    let png = ensure_png(png)?;
    let v2 = to_v2(data);
    let mut v3 = v2.clone();
    v3["spec"] = json!("chara_card_v3");
    v3["spec_version"] = json!("3.0");
    let mut out = Vec::with_capacity(png.len() + 4096);
    out.extend_from_slice(PNG_SIG);
    for c in chunks(&png)? {
        if &c.kind == b"tEXt" || &c.kind == b"iTXt" {
            let key_end = c.data.iter().position(|&b| b == 0).unwrap_or(0);
            let key = &c.data[..key_end];
            if key.eq_ignore_ascii_case(b"chara") || key.eq_ignore_ascii_case(b"ccv3") {
                continue;
            }
        }
        if &c.kind == b"IEND" {
            for (key, val) in [("chara", &v2), ("ccv3", &v3)] {
                let mut payload = key.as_bytes().to_vec();
                payload.push(0);
                payload.extend_from_slice(B64.encode(serde_json::to_vec(val)?).as_bytes());
                write_chunk(&mut out, b"tEXt", &payload);
            }
        }
        write_chunk(&mut out, &c.kind, c.data);
    }
    Ok(out)
}

/// A 256x256 neutral placeholder PNG for characters without an avatar.
pub fn placeholder_png() -> Vec<u8> {
    let img = image::RgbImage::from_pixel(256, 256, image::Rgb([64, 64, 72]));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .expect("encode placeholder");
    out.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let data = json!({"name": "Alice", "description": "A test", "tags": ["x"], "first_mes": "Hi {{user}}"});
        let png = write_png_card(&placeholder_png(), &data).unwrap();
        let card = read_png_card(&png).unwrap();
        let n = normalize(&card);
        assert_eq!(n["name"], "Alice");
        assert_eq!(n["first_mes"], "Hi {{user}}");
        // Re-embedding replaces rather than duplicates.
        let png2 = write_png_card(&png, &json!({"name": "Bob"})).unwrap();
        assert_eq!(normalize(&read_png_card(&png2).unwrap())["name"], "Bob");
        assert_eq!(text_chunks(&png2).unwrap().len(), 2);
    }

    #[test]
    fn v1_card() {
        let n = normalize(&json!({"name": "Old", "description": "d", "creatorcomment": "c"}));
        assert_eq!(n["creator_notes"], "c");
    }
}

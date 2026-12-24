//! The prose of one assistant transcript entry (hooks/lib/assistant-text.mjs): every text block plus every narration
//! block, a thinking block whose signature names "narration" and whose text is filled.

use kit_base::jstext;
use serde_json::Value;

const NARRATION_SIGNATURE: &[u8] = b"narration";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Narration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: Kind,
    pub text: String,
}

/// Base64 as Node's `Buffer.from` reads it: both alphabets, other characters skipped, `=` ends the data.
fn base64_bytes(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits = 0;
    for byte in text.bytes() {
        let six = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        buffer = (buffer << 6) | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

pub fn is_narration(block: &Value) -> bool {
    block.get("type").and_then(Value::as_str) == Some("thinking")
        && block.get("thinking").and_then(Value::as_str).is_some_and(|t| !jstext::trim(t).is_empty())
        && base64_bytes(block.get("signature").and_then(Value::as_str).unwrap_or("")).windows(NARRATION_SIGNATURE.len()).any(|w| w == NARRATION_SIGNATURE)
}

/// One block per prose block of the entry's content, in order.
pub fn assistant_blocks_of(content: &Value) -> Vec<Block> {
    if let Some(text) = content.as_str() {
        return vec![Block { kind: Kind::Text, text: text.to_string() }];
    }
    let Some(blocks) = content.as_array() else { return Vec::new() };
    blocks
        .iter()
        .filter_map(|b| {
            let (kind, field) = if b.get("type").and_then(Value::as_str) == Some("text") {
                (Kind::Text, "text")
            } else if is_narration(b) {
                (Kind::Narration, "thinking")
            } else {
                return None;
            };
            Some(Block { kind, text: b.get(field)?.as_str()?.to_string() })
        })
        .collect()
}

/// The entry's prose, blocks joined by newlines; empty when it holds none.
pub fn assistant_text_of(content: &Value) -> String {
    assistant_blocks_of(content).into_iter().map(|b| b.text).collect::<Vec<_>>().join("\n")
}

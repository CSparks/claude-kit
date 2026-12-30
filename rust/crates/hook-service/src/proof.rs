//! How a client knows the service: a lease can name a port another program took since. Every request carries a nonce, and the
//! text of every answer is `<proof>\n<json>`, the proof being the HMAC-SHA256 of `<nonce>\n<json>` under the lease's token.
//! A client asks `/health` first and sends its token and its event only to a port that proved itself.

use std::io;

use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::Sha256;

pub const NONCE_HEADER: &str = "x-kit-nonce";
const RANDOM_BYTES: usize = 32;
const NONCE_LENGTHS: std::ops::RangeInclusive<usize> = 16..=128;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A token or a nonce.
pub fn random() -> io::Result<String> {
    let mut bytes = [0; RANDOM_BYTES];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(hex(&bytes))
}

/// A nonce another program chose may not decide what else the proof covers.
pub fn is_nonce(text: &str) -> bool {
    NONCE_LENGTHS.contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn mac(token: &str, nonce: &str, json: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(token.as_bytes()).expect("a key of any length");
    for part in [nonce, "\n", json] {
        mac.update(part.as_bytes());
    }
    mac
}

pub fn proved(token: &str, nonce: &str, json: &str) -> String {
    format!("{}\n{json}", hex(&mac(token, nonce, json).finalize().into_bytes()))
}

/// Whether two tokens are the same, in a time that does not tell how much of them is.
pub fn is_same(one: &str, other: &str) -> bool {
    one.len() == other.len() && one.bytes().zip(other.bytes()).fold(0, |differs, (a, b)| differs | (a ^ b)) == 0
}

/// The JSON of an answer from the holder of `token`; `None` for any other text.
pub fn open(token: &str, nonce: &str, text: &str) -> Option<Value> {
    let (_, json) = text.split_once('\n')?;
    (proved(token, nonce, json) == text).then(|| serde_json::from_str(json).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_holder_of_the_token_answers_this_nonce_with_this_text() {
        let text = proved("token", "nonce", "{\"status\":0}");
        // The value every HMAC-SHA256 gives, `hooks/service-module/proof.js` included.
        assert_eq!(text, "56ac631774cc914cb340ef79cf699a8a2fad58b6468b2ca88076950fb15c7b05\n{\"status\":0}");
        assert!(open("token", "nonce", &text).is_some());
        for (token, nonce, text) in [("other", "nonce", text.as_str()), ("token", "again", &text), ("token", "nonce", &text.replace('0', "2")), ("token", "nonce", "{}")] {
            assert_eq!(open(token, nonce, text), None);
        }
    }

    #[test]
    fn a_token_is_the_same_only_whole() {
        assert!(is_same("token", "token"));
        assert!(!is_same("token", "tokem") && !is_same("token", "toke") && !is_same("token", ""));
    }

    #[test]
    fn a_nonce_is_one_long_word() {
        assert!(is_nonce(&random().unwrap()) && is_nonce("0b5a3a0e-5d7c-4e0e-9d5c-000000000000"));
        assert!(!is_nonce("") && !is_nonce("short") && !is_nonce("0123456789abcdef\n{}"));
    }
}

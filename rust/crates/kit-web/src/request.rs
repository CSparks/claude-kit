//! A request's address and body as the routes read them.

use kit_base::jstext::trim;
use serde_json::Value;

use crate::reply::Fault;

pub struct Request {
    /// Reads nothing but the store: `GET` or `HEAD`.
    pub is_read: bool,
    pub method: String,
    /// The address without its query, as it was sent.
    pub path: String,
    /// The parts of the path, decoded.
    pub parts: Vec<String>,
    query: Vec<(String, String)>,
    pub body: Value,
}

fn hex(byte: Option<&u8>) -> Option<u8> {
    byte.and_then(|byte| char::from(*byte).to_digit(16)).and_then(|digit| u8::try_from(digit).ok())
}

/// The text of a percent-escaped one; none when an escape is broken or the bytes are no UTF-8.
fn decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while let Some(byte) = bytes.get(at) {
        if *byte == b'%' {
            out.push(hex(bytes.get(at + 1))? << 4 | hex(bytes.get(at + 2))?);
            at += 3;
        } else {
            out.push(*byte);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn pairs(query: &str) -> Vec<(String, String)> {
    let plain = |text: &str| {
        let spaced = text.replace('+', " ");
        decoded(&spaced).unwrap_or(spaced)
    };
    query.split('&').filter(|pair| !pair.is_empty()).map(|pair| pair.split_once('=').unwrap_or((pair, ""))).map(|(name, value)| (plain(name), plain(value))).collect()
}

impl Request {
    pub fn new(method: &str, address: &str, body: Value) -> Result<Request, Fault> {
        let (path, query) = address.split_once('?').unwrap_or((address, ""));
        let parts: Option<Vec<String>> = path.split('/').filter(|part| !part.is_empty()).map(decoded).collect();
        Ok(Request {
            is_read: is_read(method),
            method: method.to_string(),
            path: path.to_string(),
            parts: parts.ok_or_else(Fault::malformed)?,
            query: pairs(query),
            body,
        })
    }

    /// The first value of a query name; one with no value counts as not given.
    pub fn asked(&self, name: &str) -> Option<&str> {
        self.query.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str()).filter(|value| !value.is_empty())
    }

    /// Every value of a name that may be repeated, each once.
    pub fn all_asked(&self, name: &str) -> Vec<String> {
        distinct(self.query.iter().filter(|(known, _)| known == name).map(|(_, value)| value.as_str()))
    }

    /// A value of the body as text; none when it is not there, null, a list or an object.
    pub fn sent(&self, name: &str) -> Option<String> {
        text(self.body.get(name)?)
    }

    /// [`Request::sent`] without the space around it; none when nothing is left.
    pub fn word(&self, name: &str) -> Option<String> {
        self.sent(name).map(|sent| trim(&sent).to_string()).filter(|sent| !sent.is_empty())
    }
}

pub fn is_read(method: &str) -> bool {
    matches!(method, "GET" | "HEAD")
}

pub fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
        _ => None,
    }
}

/// The words that are not empty, each once.
pub fn distinct<'a>(words: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut known: Vec<String> = Vec::new();
    for word in words.map(trim).filter(|word| !word.is_empty()) {
        if !known.iter().any(|one| one == word) {
            known.push(word.to_string());
        }
    }
    known
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_read_as_the_page_wrote_it() {
        let asked = Request::new("GET", "/api/p%20q//t?project=a+b&project=%C3%A9&project=a+b&q=&x=%zz", Value::Null).ok().unwrap();
        assert_eq!(asked.parts, ["api", "p q", "t"]);
        assert_eq!(asked.all_asked("project"), ["a b", "é"]);
        assert_eq!((asked.asked("q"), asked.asked("x"), asked.asked("none")), (None, Some("%zz"), None));
        for broken in ["/p/%E0%A4%A", "/p/%", "/p/%4", "/p/%ff"] {
            assert_eq!(Request::new("GET", broken, Value::Null).err(), Some(Fault::malformed()), "{broken}");
        }
    }
}

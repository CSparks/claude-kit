//! What a request is answered with: `{ data, meta }`, a file, or the `{ error: { code, message } }` of a refusal.

use kit_store::cache::Unavailable;
use serde_json::{json, Value};

pub const JSON: &str = "application/json; charset=utf-8";
/// Seconds after which an answer that was not ready may be asked for again.
const ASK_AGAIN: &str = "2";

#[derive(Clone)]
pub struct Reply {
    pub status: u16,
    pub kind: &'static str,
    pub body: Vec<u8>,
    pub headers: Vec<(&'static str, String)>,
}

impl Reply {
    fn json(status: u16, body: &Value) -> Reply {
        Reply { status, kind: JSON, body: body.to_string().into_bytes(), headers: vec![("cache-control", "no-store".into())] }
    }

    pub fn data(data: Value, meta: Value) -> Reply {
        Reply::json(200, &json!({ "data": data, "meta": meta }))
    }

    pub fn written(data: Value) -> Reply {
        Reply::data(data, json!({ "written": true }))
    }

    pub fn made(data: Value) -> Reply {
        Reply { status: 201, ..Reply::written(data) }
    }
}

/// A refusal, or an answer that could not be given.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub status: u16,
    pub code: &'static str,
    pub message: String,
}

impl Fault {
    pub fn new(status: u16, code: &'static str, message: impl Into<String>) -> Fault {
        Fault { status, code, message: message.into() }
    }

    pub fn missing(message: impl Into<String>) -> Fault {
        Fault::new(404, "not_found", message)
    }

    pub fn request(message: impl Into<String>) -> Fault {
        Fault::new(400, "bad_request", message)
    }

    pub fn malformed() -> Fault {
        Fault::request("malformed request")
    }

    /// The database does not answer now; `why` goes to the error output, not to the page.
    pub fn unread(why: impl std::fmt::Display) -> Fault {
        eprintln!("[web] the work-item database did not answer: {why}");
        Fault::new(503, "warming", "The project stores are still being read; trying again.")
    }
}

impl From<Unavailable> for Fault {
    fn from(why: Unavailable) -> Fault {
        Fault::unread(why)
    }
}

/// A refusal of the ticket writer, told by its words.
impl From<String> for Fault {
    fn from(message: String) -> Fault {
        let said = message.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| said.contains(word));
        if has(&["unknown id"]) {
            Fault::missing(message)
        } else if has(&["human_only", "--human", "maintainer's call", "uat=required"]) {
            Fault::new(403, "human_only", message)
        } else if has(&["is already checked", "is already open"]) {
            // The page shows an older state: it reads again.
            Fault::new(409, "stale_criterion", message)
        } else {
            Fault::new(400, "write_failed", message)
        }
    }
}

impl From<Fault> for Reply {
    fn from(fault: Fault) -> Reply {
        let mut reply = Reply::json(fault.status, &json!({ "error": { "code": fault.code, "message": fault.message } }));
        if fault.status == 503 {
            reply.headers.push(("retry-after", ASK_AGAIN.into()));
        }
        reply
    }
}

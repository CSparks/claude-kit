//! Accepts requests, one thread each. A request without the lease's token, or one a web page could have sent, is refused on
//! its head, before its body is read.

use std::io;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use hook_holder_beat::stopped::note_stopped;
use kit_base::jstext;
use serde_json::json;

use crate::event::{self, Host, Reply};
use crate::http::{Connection, Head, TOKEN_HEADER};
use crate::proof::{is_nonce, proved, NONCE_HEADER};

/// How long a client may take to send its request, from the moment it connected.
const REQUEST_TIME: Duration = Duration::from_secs(10);
/// The wait after a connection that could not be taken: the reason, such as no free handle, outlasts the next try.
const ACCEPT_PAUSE: Duration = Duration::from_millis(50);
/// Connections that may be open without having shown the token. One more is closed, and an event sent on it goes unjudged,
/// so this is far above a burst of every agent's calls: each counts until its head is read.
pub const MOST_UNPROVED: usize = 512;

pub struct Server {
    pub host: Host,
    token: String,
    port: u16,
    leaving: AtomicBool,
    open: Arc<AtomicUsize>,
    unproved: Arc<AtomicUsize>,
    last_request: Mutex<Instant>,
}

/// What a request asks.
enum Asked<'a> {
    Health,
    /// The answer to the event of this name.
    Event(&'a str),
    /// That no check goes on for the call of this id: its turn was stopped.
    Stop(&'a str),
}

/// Counted as long as it lives, however its thread ends.
struct Counted(Arc<AtomicUsize>);

impl Counted {
    fn new(count: &Arc<AtomicUsize>) -> Counted {
        count.fetch_add(1, Ordering::SeqCst);
        Counted(Arc::clone(count))
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}

fn refusal(status: u16, error: &str) -> Reply {
    Reply::new(status, json!({ "error": error }))
}

impl Server {
    pub fn new(host: Host, token: String, port: u16) -> Arc<Server> {
        Arc::new(Server {
            host,
            token,
            port,
            leaving: AtomicBool::new(false),
            open: Arc::default(),
            unproved: Arc::default(),
            last_request: Mutex::new(Instant::now()),
        })
    }

    /// How long ago the last event came.
    pub fn quiet_for(&self) -> Duration {
        self.last_request.lock().unwrap_or_else(PoisonError::into_inner).elapsed()
    }

    /// Takes no further event; the requests still open.
    pub fn leave(&self) -> usize {
        self.leaving.store(true, Ordering::SeqCst);
        self.open.load(Ordering::SeqCst)
    }

    /// What a request asks, when it may. A page in a browser sends an `Origin`, and reaches this port under another name than
    /// the address. A service that is leaving still hears of a stop: the calls it began are its own to the end.
    fn admit<'a>(&self, head: &'a Head) -> Result<Asked<'a>, Reply> {
        let local = head.header("origin").is_empty() && head.header("host") == format!("127.0.0.1:{}", self.port);
        if !local || !is_nonce(head.header(NONCE_HEADER)) {
            return Err(refusal(403, "refused"));
        }
        let asked = match (head.method.as_str(), head.path.as_str()) {
            ("GET", "/health") => Asked::Health,
            ("POST", path) => match path.strip_prefix("/cancel/") {
                Some(call) => Asked::Stop(call),
                None => Asked::Event(path.strip_prefix("/event/").unwrap_or("")),
            },
            _ => Asked::Event(""),
        };
        if !matches!(asked, Asked::Health) && !same(head.header(TOKEN_HEADER), &self.token) {
            return Err(refusal(403, "refused"));
        }
        if !matches!(asked, Asked::Stop(_)) && self.leaving.load(Ordering::SeqCst) {
            return Err(refusal(503, "leaving"));
        }
        Ok(asked)
    }

    fn health(&self) -> Reply {
        Reply::new(200, json!({ "pid": std::process::id(), "root": self.host.kit_root, "abandoned": self.host.runner.abandoned() }))
    }

    fn serve(&self, stream: TcpStream, deadline: Instant, unproved: Counted) -> io::Result<()> {
        let mut connection = Connection::new(stream, deadline);
        let head = connection.head()?;
        // The connection goes with the reply: its end is the end of the answer for the client.
        let send = |mut connection: Connection, reply: &Reply| {
            connection.reply(reply.status, &proved(&self.token, head.header(NONCE_HEADER), &jstext::to_json(&reply.body)))
        };
        match self.admit(&head) {
            Err(refused) => connection.refuse(refused.status, &refused.body.to_string()),
            Ok(Asked::Health) => send(connection, &self.health()),
            Ok(Asked::Stop(call)) => {
                note_stopped(call);
                send(connection, &Reply::new(200, json!({})))
            }
            Ok(Asked::Event(event)) => {
                drop(unproved);
                let body = connection.body(&head)?;
                *self.last_request.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
                event::answer_then(&self.host, event, &body, |reply| send(connection, reply))
            }
        }
    }

    /// Serves until the process ends.
    pub fn accept(self: Arc<Server>, listener: TcpListener) {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                thread::sleep(ACCEPT_PAUSE);
                continue;
            };
            let deadline = Instant::now() + REQUEST_TIME;
            if self.unproved.load(Ordering::SeqCst) >= MOST_UNPROVED {
                continue;
            }
            let (open, unproved) = (Counted::new(&self.open), Counted::new(&self.unproved));
            let server = Arc::clone(&self);
            let _ = thread::Builder::new().name("request".into()).spawn(move || {
                let _open = open;
                let _ = server.serve(stream, deadline, unproved);
            });
        }
    }
}

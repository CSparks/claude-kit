//! Accepts requests, one thread each. A request without the lease's token, or one a web page could have sent, is refused
//! before anything of it is read as an event.

use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::event::{self, Host, Reply};
use crate::http::{self, Request, TOKEN_HEADER};

pub struct Server {
    pub host: Host,
    token: String,
    port: u16,
    leaving: AtomicBool,
    open: AtomicUsize,
    last_request: Mutex<Instant>,
}

impl Server {
    pub fn new(host: Host, token: String, port: u16) -> Arc<Server> {
        Arc::new(Server {
            host,
            token,
            port,
            leaving: AtomicBool::new(false),
            open: AtomicUsize::new(0),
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

    /// A page in a browser sends an `Origin`, and reaches this port under another name than the address.
    fn is_ours(&self, request: &Request) -> bool {
        let same = |a: &str, b: &str| a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0;
        same(request.header(TOKEN_HEADER), &self.token)
            && request.header("origin").is_empty()
            && request.header("host") == format!("127.0.0.1:{}", self.port)
    }

    fn reply(&self, request: &Request) -> Reply {
        if !self.is_ours(request) {
            return Reply::new(403, json!({ "error": "refused" }));
        }
        if self.leaving.load(Ordering::SeqCst) {
            return Reply::new(503, json!({ "error": "leaving" }));
        }
        match (request.method.as_str(), request.path.strip_prefix("/event/")) {
            ("POST", Some(name)) => {
                *self.last_request.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
                event::answer(&self.host, name, &request.body)
            }
            ("GET", None) if request.path == "/health" => {
                Reply::new(200, json!({ "pid": std::process::id(), "root": self.host.kit_root, "abandoned": self.host.runner.abandoned() }))
            }
            _ => Reply::new(404, json!({ "error": "no such request" })),
        }
    }

    fn serve(&self, mut stream: TcpStream) {
        if let Ok(request) = http::read_request(&mut stream) {
            let _ = http::write_reply(&mut stream, &self.reply(&request));
        }
    }

    /// Serves until the process ends.
    pub fn accept(self: Arc<Server>, listener: TcpListener) {
        for stream in listener.incoming().flatten() {
            let server = Arc::clone(&self);
            // Counted down however the thread ends, a panic included.
            let open = Open::new(&server);
            let _ = thread::Builder::new().name("request".into()).spawn(move || {
                let _open = open;
                server.serve(stream);
            });
        }
    }
}

struct Open(Arc<Server>);

impl Open {
    fn new(server: &Arc<Server>) -> Open {
        server.open.fetch_add(1, Ordering::SeqCst);
        Open(Arc::clone(server))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::SeqCst);
    }
}

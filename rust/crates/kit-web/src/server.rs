//! One connection, one request, one thread. A refused request is answered on its head, before its body is read.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use kit_service_link::http::{Connection, Head};
use serde_json::Value;

use crate::guard::{admit, is_from_other_site};
use crate::reply::{Fault, Reply};
use crate::request::{is_read, Request};
use crate::{routes, stream, Web, PAGE_ORIGINS};

/// How long a client may take to send its request, from the moment it connected.
const REQUEST_TIME: Duration = Duration::from_secs(10);
const WRITE_TIME: Duration = Duration::from_secs(10);
/// The wait after a connection that could not be taken: the reason, such as no free handle, outlasts the next try.
const ACCEPT_PAUSE: Duration = Duration::from_millis(50);
/// How long a client may take to close its side after the answer.
const CLOSE_TIME: Duration = Duration::from_millis(200);
/// Far above the tabs one person has open, each of which holds a stream.
const MOST_OPEN: usize = 256;
const MOST_BODY: usize = 100 * 1024;
/// These ask whether the server is up: they are no sign of a reader.
const PROBES: [&str; 2] = ["/health", "/api/resident"];

/// Counted as long as it lives, however its thread ends.
pub struct Counted(Arc<AtomicUsize>);

impl Counted {
    pub fn one_of(open: &Arc<AtomicUsize>) -> Counted {
        open.fetch_add(1, Ordering::SeqCst);
        Counted(Arc::clone(open))
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn body(connection: &mut Connection, head: &Head) -> Result<Value, Fault> {
    if is_read(&head.method) {
        return Ok(Value::Null);
    }
    if head.header("content-length").parse().is_ok_and(|length: usize| length > MOST_BODY) {
        return Err(Fault::new(413, "bad_request", "malformed request"));
    }
    let text = connection.body(head).map_err(|_| Fault::malformed())?;
    if text.is_empty() {
        return Ok(Value::Object(serde_json::Map::new()));
    }
    serde_json::from_str(&text).ok().filter(|body: &Value| body.is_object() || body.is_array()).ok_or_else(Fault::malformed)
}

fn send(stream: &mut TcpStream, head: &Head, reply: &Reply) -> io::Result<()> {
    let mut out = format!("HTTP/1.1 {} -\r\ncontent-type: {}\r\ncontent-length: {}\r\nx-content-type-options: nosniff\r\nconnection: close\r\n", reply.status, reply.kind, reply.body.len());
    for (name, value) in &reply.headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str(&shared_with(head));
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    if head.method != "HEAD" {
        bytes.extend_from_slice(&reply.body);
    }
    stream.write_all(&bytes)?;
    stream.flush()
}

/// The header that lets the page read an answer while another server shows it.
pub fn shared_with(head: &Head) -> String {
    let origin = head.header("origin");
    if PAGE_ORIGINS.contains(&origin) { format!("access-control-allow-origin: {origin}\r\nvary: Origin\r\n") } else { String::new() }
}

/// Ends the answer and lets the client close, taking in what it still sends: a connection dropped at once can be cut off
/// before the client has read all of it.
fn finish(stream: &mut TcpStream) -> io::Result<()> {
    stream.shutdown(Shutdown::Write)?;
    stream.set_read_timeout(Some(CLOSE_TIME))?;
    let until = Instant::now() + CLOSE_TIME;
    let mut chunk = [0; 1024];
    while Instant::now() < until && matches!(stream.read(&mut chunk), Ok(1..)) {}
    Ok(())
}

impl Web {
    pub(crate) fn accept(self: &Arc<Web>, listener: &TcpListener) {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                thread::sleep(ACCEPT_PAUSE);
                continue;
            };
            if self.leaving.load(Ordering::SeqCst) {
                return;
            }
            // This thread is counted too.
            if self.open.load(Ordering::SeqCst) > MOST_OPEN {
                continue;
            }
            let (counted, web) = (Counted::one_of(&self.open), Arc::clone(self));
            // A client that left ends its own request only.
            let _ = thread::Builder::new().name("web-request".into()).spawn(move || {
                let _counted = counted;
                let _ = web.serve(stream);
            });
        }
    }

    fn serve(self: &Arc<Web>, mut stream: TcpStream) -> io::Result<()> {
        stream.set_write_timeout(Some(WRITE_TIME))?;
        stream.set_nodelay(true)?;
        let mut connection = Connection::new(stream.try_clone()?, Instant::now() + REQUEST_TIME);
        let head = connection.head()?;
        if let Err(refused) = admit(&head, self.port) {
            send(&mut stream, &head, &refused.into())?;
            return finish(&mut stream);
        }
        let path = head.path.split('?').next().unwrap_or_default();
        if !is_from_other_site(&head) && !PROBES.contains(&path) {
            self.touch();
        }
        if head.method == "GET" && path == stream::PATH {
            return self.stream(stream, &head);
        }
        let answered = body(&mut connection, &head).and_then(|body| Request::new(&head.method, &head.path, body)).and_then(|asked| routes::answer(self, &head.path, asked));
        send(&mut stream, &head, &answered.unwrap_or_else(Reply::from))?;
        finish(&mut stream)
    }
}

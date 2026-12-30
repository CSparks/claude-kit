//! The little HTTP the service speaks: one request per connection, a body of known length, a text answer.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub const TOKEN_HEADER: &str = "x-kit-token";
/// The id of the tool call an event is of, from a client that keeps nothing between two events: the service then remembers
/// which calls began with it, and takes the end of the connection before the answer as the end of the wait for the call.
pub const CALL_HEADER: &str = "x-kit-call";
const MAX_HEAD: usize = 32 * 1024;
const MAX_BODY: usize = 64 * 1024 * 1024;
const MAX_HEADERS: usize = 48;
const CHUNK: usize = 16 * 1024;
const WRITE_TIME: Duration = Duration::from_secs(10);
/// How long a refused client's unread bytes are taken in, so that closing does not cut the answer off.
const DISCARD_TIME: Duration = Duration::from_millis(200);

/// A request without its body.
#[derive(Debug, Default)]
pub struct Head {
    pub method: String,
    pub path: String,
    headers: Vec<(String, String)>,
}

impl Head {
    /// A header's value; the name is written in lower case.
    pub fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(known, _)| known == name).map_or("", |(_, value)| value.as_str())
    }
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// The head and the count of its bytes; `None` while it is incomplete.
fn parse_head(bytes: &[u8]) -> io::Result<Option<(Head, usize)>> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut head = httparse::Request::new(&mut headers);
    let httparse::Status::Complete(length) = head.parse(bytes).map_err(|error| bad(&error.to_string()))? else { return Ok(None) };
    let headers = head.headers.iter().map(|h| (h.name.to_lowercase(), String::from_utf8_lossy(h.value).trim().to_string())).collect();
    let text = |part: Option<&str>| part.unwrap_or("").to_string();
    Ok(Some((Head { method: text(head.method), path: text(head.path), headers }, length)))
}

/// A connection whose whole request has to be in by one moment, however slowly its bytes come.
pub struct Connection {
    stream: TcpStream,
    deadline: Instant,
    /// What came in and is not used yet.
    bytes: Vec<u8>,
    /// Set once the answer goes out, while something waits for the client to leave before that.
    answered: Option<Arc<AtomicBool>>,
}

impl Connection {
    pub fn new(stream: TcpStream, deadline: Instant) -> Connection {
        Connection { stream, deadline, bytes: Vec::new(), answered: None }
    }

    /// Runs `left` when the client closes the connection before it has its answer. For a request that is read whole.
    pub fn watch(&mut self, left: impl FnOnce() + Send + 'static) -> io::Result<()> {
        let mut stream = self.stream.try_clone()?;
        stream.set_read_timeout(None)?;
        let answered = Arc::new(AtomicBool::new(false));
        self.answered = Some(Arc::clone(&answered));
        thread::Builder::new().name("watch".into()).spawn(move || {
            let gone = !matches!(stream.read(&mut [0]), Ok(1..));
            if gone && !answered.load(Ordering::SeqCst) {
                left();
            }
        })?;
        Ok(())
    }

    fn more(&mut self) -> io::Result<()> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        let mut chunk = [0; CHUNK];
        let count = self.stream.read(&mut chunk)?;
        if count == 0 {
            return Err(bad("the request ended early"));
        }
        self.bytes.extend_from_slice(&chunk[..count]);
        Ok(())
    }

    pub fn head(&mut self) -> io::Result<Head> {
        loop {
            if let Some((head, length)) = parse_head(&self.bytes)? {
                self.bytes.drain(..length);
                return Ok(head);
            }
            if self.bytes.len() > MAX_HEAD {
                return Err(bad("the head is too long"));
            }
            self.more()?;
        }
    }

    pub fn body(&mut self, head: &Head) -> io::Result<String> {
        let length: usize = match head.header("content-length") {
            "" => 0,
            text => text.parse().map_err(|_| bad("the length is no number"))?,
        };
        if length > MAX_BODY {
            return Err(bad("the body is too long"));
        }
        while self.bytes.len() < length {
            self.more()?;
        }
        Ok(String::from_utf8_lossy(&self.bytes[..length]).into_owned())
    }

    pub fn reply(&mut self, status: u16, text: &str) -> io::Result<()> {
        if let Some(answered) = &self.answered {
            answered.store(true, Ordering::SeqCst);
        }
        self.stream.set_write_timeout(Some(WRITE_TIME))?;
        let head = format!("HTTP/1.1 {status} -\r\ncontent-type: text/plain; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", text.len());
        self.stream.write_all(head.as_bytes())?;
        self.stream.write_all(text.as_bytes())?;
        self.stream.flush()?;
        // The watcher holds the connection too, so dropping this end alone would not close it.
        if self.answered.is_some() { self.stream.shutdown(Shutdown::Both) } else { Ok(()) }
    }

    /// Answers a request whose body was not read.
    pub fn refuse(&mut self, status: u16, text: &str) -> io::Result<()> {
        self.reply(status, text)?;
        self.stream.shutdown(Shutdown::Write)?;
        self.deadline = Instant::now() + DISCARD_TIME;
        while self.more().is_ok() {
            self.bytes.clear();
        }
        Ok(())
    }
}

/// A request whose last byte is on its way: from here on the other side may act on it.
pub struct Asked(Connection);

/// Sends one request to a port of this machine. After an error the other side does not have all of it.
pub fn request(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str, wait: Duration) -> io::Result<Asked> {
    let mut stream = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), wait)?;
    stream.set_write_timeout(Some(wait))?;
    let headers: String = headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
    stream.write_all(format!("{method} {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\n{headers}content-length: {}\r\n\r\n", body.len()).as_bytes())?;
    stream.write_all(body.as_bytes())?;
    Ok(Asked(Connection::new(stream, Instant::now())))
}

impl Asked {
    /// The status and the text of the answer, all of it within `wait`.
    pub fn answer(self, wait: Duration) -> io::Result<(u16, String)> {
        let mut answer = Connection { deadline: Instant::now() + wait, ..self.0 };
        // The answer ends with the connection.
        while answer.bytes.len() <= MAX_BODY {
            match answer.more() {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::InvalidData => break,
                Err(error) => return Err(error),
            }
        }
        let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
        let mut read = httparse::Response::new(&mut headers);
        match read.parse(&answer.bytes).map_err(|error| bad(&error.to_string()))? {
            httparse::Status::Complete(length) => Ok((read.code.unwrap_or(0), String::from_utf8_lossy(&answer.bytes[length..]).into_owned())),
            httparse::Status::Partial => Err(bad("the answer ended early")),
        }
    }
}

/// One request to a port of this machine, `wait` for all of it: the status and the text of the answer.
pub fn send(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str, wait: Duration) -> io::Result<(u16, String)> {
    request(port, method, path, headers, body, wait)?.answer(wait)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn a_service_that_takes_nothing_in_is_given_up_in_the_time_of_the_request() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let (port, time) = (listener.local_addr().unwrap().port(), Duration::from_millis(300));
        let (over, ended) = std::sync::mpsc::channel();
        let sender = thread::spawn(move || {
            let started = Instant::now();
            let sent = send(port, "POST", "/", &[], &"x".repeat(MAX_BODY / 2), time);
            over.send((sent.map_err(|error| error.kind()), started.elapsed())).unwrap();
        });
        let held = listener.accept().unwrap();
        let outcome = ended.recv_timeout(time * 20);
        drop(held);
        sender.join().unwrap();
        let (sent, took) = outcome.expect("it still writes");
        assert!(sent.is_err_and(|kind| [io::ErrorKind::TimedOut, io::ErrorKind::WouldBlock].contains(&kind)) && took < time * 10, "{took:?}");
    }

    #[test]
    fn a_client_that_trickles_its_request_is_cut_off_at_the_one_deadline() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = thread::spawn(move || {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            // Every byte comes well inside the time; all of them would take ten times as long.
            while stream.write_all(b"G").is_ok() {
                thread::sleep(Duration::from_millis(20));
            }
        });
        let time = Duration::from_millis(300);
        let started = Instant::now();
        let mut connection = Connection::new(listener.accept().unwrap().0, started + time);
        assert!(connection.head().is_err());
        assert!(started.elapsed() >= time && started.elapsed() < time * 5, "{:?}", started.elapsed());
        drop(connection);
        client.join().unwrap();
    }
}

//! The little HTTP the service speaks: one request per connection, a body of known length, a JSON answer.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::Value;

use crate::event::Reply;

pub const TOKEN_HEADER: &str = "x-kit-token";
const MAX_HEAD: usize = 32 * 1024;
const MAX_BODY: usize = 64 * 1024 * 1024;
const MAX_HEADERS: usize = 48;
/// How long a client may take to send its request.
const READ_TIME: Duration = Duration::from_secs(10);

#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub body: String,
    headers: Vec<(String, String)>,
}

impl Request {
    /// A header's value; the name is written in lower case.
    pub fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(known, _)| known == name).map_or("", |(_, value)| value.as_str())
    }
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// The request without its body, and the count of bytes its head took; `None` while the head is incomplete.
fn read_head(bytes: &[u8]) -> io::Result<Option<(Request, usize)>> {
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut head = httparse::Request::new(&mut headers);
    let httparse::Status::Complete(length) = head.parse(bytes).map_err(|error| bad(&error.to_string()))? else { return Ok(None) };
    let headers = head.headers.iter().map(|h| (h.name.to_lowercase(), String::from_utf8_lossy(h.value).trim().to_string())).collect();
    let text = |part: Option<&str>| part.unwrap_or("").to_string();
    Ok(Some((Request { method: text(head.method), path: text(head.path), body: String::new(), headers }, length)))
}

pub fn read_request(stream: &mut TcpStream) -> io::Result<Request> {
    stream.set_read_timeout(Some(READ_TIME))?;
    let mut bytes = Vec::new();
    let mut chunk = [0; 16 * 1024];
    let mut more = |bytes: &mut Vec<u8>| -> io::Result<()> {
        let count = stream.read(&mut chunk)?;
        if count == 0 {
            return Err(bad("the request ended early"));
        }
        bytes.extend_from_slice(&chunk[..count]);
        Ok(())
    };
    let (mut request, head) = loop {
        if let Some(read) = read_head(&bytes)? {
            break read;
        }
        if bytes.len() > MAX_HEAD {
            return Err(bad("the head is too long"));
        }
        more(&mut bytes)?;
    };
    let length: usize = match request.header("content-length") {
        "" => 0,
        text => text.parse().map_err(|_| bad("the length is no number"))?,
    };
    if length > MAX_BODY {
        return Err(bad("the body is too long"));
    }
    while bytes.len() < head + length {
        more(&mut bytes)?;
    }
    request.body = String::from_utf8_lossy(&bytes[head..head + length]).into_owned();
    Ok(request)
}

pub fn write_reply(stream: &mut TcpStream, reply: &Reply) -> io::Result<()> {
    let body = reply.body.to_string();
    let head = format!("HTTP/1.1 {} -\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", reply.status, body.len());
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

/// One request to a service on this machine: the status and the JSON it answered.
pub fn send(port: u16, method: &str, path: &str, token: &str, body: &str, wait: Duration) -> io::Result<(u16, Value)> {
    let mut stream = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), wait)?;
    stream.set_read_timeout(Some(wait))?;
    let head = format!("{method} {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\n{TOKEN_HEADER}: {token}\r\ncontent-length: {}\r\n\r\n", body.len());
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer)?;
    let mut headers = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut read = httparse::Response::new(&mut headers);
    match read.parse(&answer).map_err(|error| bad(&error.to_string()))? {
        httparse::Status::Complete(length) => {
            Ok((read.code.unwrap_or(0), serde_json::from_slice(&answer[length..]).unwrap_or(Value::Null)))
        }
        httparse::Status::Partial => Err(bad("the answer ended early")),
    }
}

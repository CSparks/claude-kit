//! The question counts as they change: an open page shows what any session records without being loaded again.

use std::io::{self, Write};
use std::net::TcpStream;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use hook_reply_rules::asked_store::question_counts;
use kit_service_link::http::Head;

use crate::questions::{counts_value, mark_of};
use crate::server::shared_with;
use crate::Web;

pub const PATH: &str = "/api/questions/stream";
const LOOK: Duration = Duration::from_millis(1_500);
/// A line this often finds a client that left, and says that a page is being read.
const KEEP: Duration = Duration::from_secs(25);

impl Web {
    pub(crate) fn stream(&self, mut stream: TcpStream, head: &Head) -> io::Result<()> {
        let dir = self.asked();
        let shared = shared_with(head);
        write!(stream, "HTTP/1.1 200 -\r\ncontent-type: text/event-stream\r\ncache-control: no-cache\r\nconnection: close\r\n{shared}\r\n")?;
        let mut mark = mark_of(&dir);
        let send_counts = |stream: &mut TcpStream| {
            write!(stream, "event: counts\ndata: {}\n\n", counts_value(&question_counts(&dir)))?;
            stream.flush()
        };
        send_counts(&mut stream)?;
        let mut kept = Instant::now();
        while !self.leaving.load(Ordering::SeqCst) {
            thread::sleep(LOOK);
            let now = mark_of(&dir);
            if now != mark {
                mark = now;
                send_counts(&mut stream)?;
            }
            if kept.elapsed() >= KEEP {
                kept = Instant::now();
                stream.write_all(b": keepalive\n\n")?;
                self.touch();
            }
        }
        Ok(())
    }
}

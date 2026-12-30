//! The status line command of Claude Code (`statusLine` in its settings): the line's JSON on standard input, the line on
//! standard output.

use std::io::{self, Read, Write};

use kit_base::{Clock, Env};
use kit_status_line::draw;

fn main() {
    let mut raw = Vec::new();
    // A line drawn from nothing is better than none.
    let _ = io::stdin().read_to_end(&mut raw);
    let input = serde_json::from_slice(&raw).unwrap_or_default();
    let line = draw(&input, &Env::from_process(), Clock::system().now_ms);
    let _ = io::stdout().write_all(line.as_bytes());
}

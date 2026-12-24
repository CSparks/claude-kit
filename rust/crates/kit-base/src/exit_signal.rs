//! A check ending early with an exit status. A Rust check returns instead of exiting; this carries the status up
//! through `?` where the JavaScript unwound with `process.exit`.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitSignal(pub i32);

impl fmt::Display for ExitSignal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the check exited with {}", self.0)
    }
}

impl std::error::Error for ExitSignal {}

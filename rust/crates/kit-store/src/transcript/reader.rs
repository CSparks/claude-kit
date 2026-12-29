//! A session transcript's digest, read incrementally ([`super::kept`]); the checks of one event share one read.

use std::io;
use std::sync::Arc;

use kit_base::Env;

use super::digest::Digest;
use super::kept::{Cache, FromLines};

impl FromLines for Digest {
    fn line(&mut self, line: &[u8]) {
        self.push_line(line, true);
    }
}

static DIGESTS: Cache<Digest> = Cache::new();

pub struct Reading {
    pub digest: Arc<Digest>,
    /// Bytes this call read, the check of the old part apart.
    pub bytes_read: u64,
}

/// What the file holds now.
pub fn read(path: &str) -> io::Result<Reading> {
    DIGESTS.read(path).map(|(digest, bytes_read)| Reading { digest, bytes_read })
}

/// [`read`], once for all the checks of an event. `None` when the file cannot be read, which is not an empty transcript.
pub fn shared(env: &Env, path: &str) -> Option<Arc<Digest>> {
    env.once("transcript", path, |_| read(path).ok().map(|reading| reading.digest))
}

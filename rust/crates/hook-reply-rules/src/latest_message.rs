//! The maintainer's newest message in a transcript, mid-turn ones included (hooks/lib/latest-message.mjs). The
//! shared digest keeps it as the transcript grows.

use kit_store::transcript::Digest;

use crate::turn_transcript::read_text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Latest {
    pub text: String,
    /// A turn has ended since it: a closing reply already went out.
    pub answered: bool,
}

/// `None` when the digest holds no message of his.
pub fn latest_of(digest: &Digest) -> Option<Latest> {
    digest.latest.as_ref().map(|(text, answered)| Latest { text: text.clone(), answered: *answered })
}

/// `latest_of` the whole file, `None` too when it is unreadable.
pub fn latest_message(file: &str) -> Option<Latest> {
    latest_of(&Digest::whole(&read_text(file)?))
}

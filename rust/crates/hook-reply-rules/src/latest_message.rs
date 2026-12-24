//! The maintainer's newest message in a transcript, mid-turn ones included (hooks/lib/latest-message.mjs).

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Latest {
    pub text: String,
    /// A turn has ended since it: a closing reply already went out.
    pub answered: bool,
}

/// `None` when the file is unreadable or holds no message of his.
pub fn latest_message(_file: &str) -> Option<Latest> {
    todo!()
}

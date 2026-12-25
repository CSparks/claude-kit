//! Where a shell's quotes open and close, `$'...'` included, one unit at a time.

use crate::js::u;

/// Whether the `'` at `at` opens a `$'...'` string: an odd run of `$` stands before it, and no backslash escapes the run.
fn ansi_opens(text: &[u16], at: usize) -> bool {
    let dollars = text[..at].iter().rev().take_while(|&&c| c == u(b'$')).count();
    let slashes = text[..at - dollars].iter().rev().take_while(|&&c| c == u(b'\\')).count();
    // An escaped first `$` leaves the others to pair up.
    (dollars - (slashes % 2).min(dollars)) % 2 == 1
}

#[derive(Clone, Copy, Default)]
pub(super) struct Quotes {
    /// The quote character the reader stands in, zero outside quotes.
    pub open: u16,
    ansi: bool,
}

impl Quotes {
    /// Reads the unit at `at` and answers how many it takes: two for a backslash escape. `escapes` is whether a
    /// backslash escapes, `ansi_strings` whether `$'...'` reads its backslashes.
    pub(super) fn step(&mut self, text: &[u16], at: usize, escapes: bool, ansi_strings: bool) -> usize {
        let c = text[at];
        if escapes && c == u(b'\\') && (self.open == 0 || self.open == u(b'"') || self.ansi) {
            return 2;
        }
        if self.open != 0 {
            if c == self.open {
                *self = Self::default();
            }
        } else if c == u(b'"') || c == u(b'\'') {
            self.open = c;
            self.ansi = ansi_strings && c == u(b'\'') && ansi_opens(text, at);
        }
        1
    }
}

/// Which units of `text` stand inside quotes, its quote marks and escaped units included.
pub(super) fn quoted_positions(text: &[u16], escapes: bool, ansi_strings: bool) -> Vec<u16> {
    let mut quoted = vec![0; text.len() + 1];
    let mut quotes = Quotes::default();
    let mut i = 0;
    while i < text.len() {
        let before = quotes.open;
        let taken = quotes.step(text, i, escapes, ansi_strings);
        let inside = if before != 0 { before } else { quotes.open };
        if taken == 2 {
            quoted[i] = before;
            quoted[i + 1] = if before != 0 { before } else { text[i] };
        } else {
            quoted[i] = inside;
        }
        i += taken;
    }
    quoted
}

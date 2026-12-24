//! An `echo` or `printf` whose output a shell runs hands its text on as a command, so an `install` quoted there is judged
//! as the copy tool unless a command in that text owns it (KIT-T2286, a deliberate difference from the JavaScript).

use super::package_install::leads_no_install;
use crate::shell_lexer::{words, LexOptions};

const QUOTES: [char; 2] = ['"', '\''];

/// `segment` is the text of a segment `echo` or `printf` leads; true when what it prints holds an unowned `install`.
pub fn prints_an_install(segment: &str, shell: &str) -> bool {
    let printed: Vec<String> = words(segment, LexOptions::shell(shell))
        .into_iter()
        .filter(|word| !word.redirect)
        .map(|word| word.value)
        .skip(1)
        .skip_while(|value| value.starts_with('-'))
        .collect();
    // Escaped quotes reach the reading shell as quotes around the whole command.
    !leads_no_install(printed.join(" ").trim_matches(QUOTES), shell)
}

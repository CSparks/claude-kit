//! The operand text of a delete: the text after the command word up to the first segment boundary found outside every
//! group, substitution and backtick span.
//!
//! The cut fails closed: a construct the lexer marks before the boundary, or a typographic quote or an unknown shell's
//! escape character anywhere, leaves the text whole, so every word is judged.

use crate::js;
use crate::shell_lexer::{lex, reason, LexOptions, TokenKind};

/// True for a bare `$?`, `$!`, `$$` or `$#`: a number, never a file.
pub fn is_status_parameter(word: &str) -> bool {
    matches!(word, "$?" | "$!" | "$$" | "$#")
}

/// `shell`: `bash`, `powershell`, `cmd`, or empty for unknown.
pub fn delete_operand_text(arg_text: &str, shell: &str) -> String {
    let lexed = lex(arg_text, LexOptions::shell(shell));
    if lexed.marks.iter().any(|m| m.reason == reason::TYPOGRAPHIC || m.reason == reason::UNKNOWN_ESCAPE) {
        return arg_text.to_string();
    }
    let boundary = lexed.tokens.iter().find(|t| t.kind == TokenKind::Op && t.depth == Some(0));
    match boundary {
        Some(boundary) if !lexed.marks.iter().any(|m| m.at < boundary.start) => {
            js::string(js::slice(&js::units(arg_text), 0, boundary.start))
        }
        _ => arg_text.to_string(),
    }
}

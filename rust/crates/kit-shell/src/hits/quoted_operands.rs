//! The operands of a writing command as the shell reads them: a quoted path that holds a space is one operand.

use crate::shell_lexer::{lex, words, LexOptions, TokenKind};

/// The operand paths of the text after a tool word. `blind_operands` (the whitespace and quote split) answers when no
/// shell is named or the quoting is ambiguous, and its pieces join the answer for an operand that holds a substitution.
pub fn path_operands(arg_text: &str, blind_operands: Vec<String>, shell: &str) -> Vec<String> {
    if shell.is_empty() {
        return blind_operands;
    }
    let lexed = lex(arg_text, LexOptions::shell(shell));
    if lexed.ambiguity.is_some() {
        return blind_operands;
    }
    let mut out = Vec::new();
    for word in lexed.tokens.into_iter().filter(|t| t.kind == TokenKind::Word) {
        let substitutes = word.raw.contains("$(") || word.raw.contains('`');
        out.push(word.literal);
        if substitutes {
            out.extend(words(&word.raw, LexOptions { blind: true, ..LexOptions::default() }).into_iter().map(|w| w.raw));
        }
    }
    out
}

//! Whether PowerShell text may run a command of its own: any `$(`, or a `(` outside quotes. A backtick escapes outside
//! single quotes, a backslash is a plain character, a single-quoted string is literal. Used to fail closed where the bash
//! substitution reader does not apply.

const ESCAPE: char = '`';

pub fn runs_code(text: &str) -> bool {
    if text.contains("$(") {
        return true;
    }
    let mut quote = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == ESCAPE && quote != Some('\'') {
            chars.next();
        } else if let Some(open) = quote {
            if c == open {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
        } else if c == '(' {
            return true;
        }
    }
    false
}

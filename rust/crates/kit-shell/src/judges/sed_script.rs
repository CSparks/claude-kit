//! Whether a sed call writes a file or runs a program by its script: the `w`, `W` and `e` commands, the `w` and `e`
//! flags of `s`, or a script loaded with `-f`. An option that is not listed, and a script this reader cannot follow to
//! its end, count as writing.

use std::iter::Peekable;
use std::str::Chars;

type Script<'a> = Peekable<Chars<'a>>;

/// Commands that take no argument.
const PLAIN: &str = "dDpPnNgGhHx=zF";
/// Short options that take no value and only read.
const SHORT: &str = "bnErsuz";
/// Long options that take no value and only read; any abbreviation of one is taken for it.
const LONG: [&str; 12] = [
    "quiet", "silent", "regexp-extended", "separate", "sandbox", "posix", "null-data", "zero-terminated", "unbuffered",
    "debug", "help", "version",
];

/// True when the call whose arguments are `args` may write or run through its script.
pub(super) fn sed_writes(args: &[String]) -> bool {
    let mut scripts: Vec<&str> = Vec::new();
    let mut operands: Vec<&str> = Vec::new();
    let mut words = args.iter().map(String::as_str);
    while let Some(word) = words.next() {
        if word == "--" {
            operands.extend(words.by_ref());
        } else if let Some(long) = word.strip_prefix("--") {
            let (name, value) = long.split_once('=').map_or((long, None), |(n, v)| (n, Some(v)));
            if "file".starts_with(name) {
                return true;
            }
            if "expression".starts_with(name) || "line-length".starts_with(name) {
                let held = value.or_else(|| words.next());
                if held.is_some_and(|v| v.starts_with('-')) {
                    return true;
                }
                if "expression".starts_with(name) {
                    scripts.extend(held);
                }
            } else if !LONG.iter().any(|known| known.starts_with(name)) {
                return true;
            }
        } else if let Some(cluster) = word.strip_prefix('-').filter(|c| !c.is_empty()) {
            for (at, flag) in cluster.char_indices() {
                let attached = &cluster[at + flag.len_utf8()..];
                match flag {
                    'f' => return true,
                    'e' | 'l' => {
                        let value = if attached.is_empty() { words.next() } else { Some(attached) };
                        if value.is_some_and(|v| v.starts_with('-')) {
                            return true;
                        }
                        if flag == 'e' {
                            scripts.extend(value);
                        }
                    }
                    c if SHORT.contains(c) => continue,
                    _ => return true,
                }
                break;
            }
        } else {
            operands.push(word);
        }
    }
    if scripts.is_empty() {
        scripts.extend(operands.first());
    }
    script_writes(&scripts.join("\n"))
}

fn skip_while(script: &mut Script, keep: impl Fn(char) -> bool) {
    while script.next_if(|&c| keep(c)).is_some() {}
}

/// Past the next unescaped `delimiter`; false when there is none.
fn past(script: &mut Script, delimiter: char) -> bool {
    while let Some(c) = script.next() {
        if c == delimiter {
            return true;
        }
        if c == '\\' {
            script.next();
        }
    }
    false
}

/// One line address, when one stands here; false for an unterminated one.
fn skip_address(script: &mut Script) -> bool {
    let delimiter = match script.peek() {
        Some('/') => script.next(),
        Some('\\') => {
            script.next();
            script.next()
        }
        _ => {
            skip_while(script, |c| c.is_ascii_digit() || c == '$' || c == '~' || c == '+');
            return true;
        }
    };
    let closed = delimiter.is_some_and(|d| past(script, d));
    skip_while(script, |c| c == 'I' || c == 'M');
    closed
}

/// The two parts and the flags of an `s` or `y` command.
fn substitution_writes(script: &mut Script, command: char) -> bool {
    let Some(delimiter) = script.next().filter(|&d| d != '\n') else { return true };
    if !past(script, delimiter) || !past(script, delimiter) {
        return true;
    }
    while let Some(flag) = script.next_if(|&c| !matches!(c, ';' | '\n' | '}' | '#')) {
        let harmless = command == 's' && (flag.is_ascii_digit() || "gpiImM \t\r".contains(flag));
        if !harmless && !flag.is_whitespace() {
            return true;
        }
    }
    false
}

fn script_writes(text: &str) -> bool {
    let mut script = text.chars().peekable();
    let mut open = 0usize;
    loop {
        while let Some(c) = script.next_if(|&c| c.is_whitespace() || c == ';' || c == '{' || c == '}') {
            match c {
                '{' => open += 1,
                '}' => match open.checked_sub(1) {
                    Some(left) => open = left,
                    None => return true,
                },
                _ => {}
            }
        }
        if script.peek().is_none() {
            return open > 0;
        }
        if !skip_address(&mut script) {
            return true;
        }
        skip_while(&mut script, |c| c == ' ' || c == '\t');
        if script.next_if_eq(&',').is_some() {
            skip_while(&mut script, |c| c == ' ' || c == '\t');
            if !skip_address(&mut script) {
                return true;
            }
        }
        skip_while(&mut script, |c| c == ' ' || c == '\t' || c == '!');
        // An address with no command is no script sed can run.
        let Some(command) = script.next() else { return true };
        match command {
            '{' => open += 1,
            ';' | '\n' => {}
            's' | 'y' => {
                if substitution_writes(&mut script, command) {
                    return true;
                }
            }
            '#' => skip_while(&mut script, |c| c != '\n'),
            // The rest of the line is text; a backslash carries it on.
            'a' | 'i' | 'c' => {
                while let Some(c) = script.next_if(|&c| c != '\n') {
                    if c == '\\' {
                        script.next();
                    }
                }
            }
            // A file name runs to the end of its line, a backslash and all.
            'r' | 'R' => skip_while(&mut script, |c| c != '\n'),
            ':' | 'b' | 't' | 'T' => {
                skip_while(&mut script, |c| c == ' ' || c == '\t');
                skip_while(&mut script, |c| !c.is_whitespace() && c != ';' && c != '}');
            }
            'v' => skip_while(&mut script, |c| c != ';' && c != '\n'),
            'q' | 'Q' | 'l' => skip_while(&mut script, |c| c.is_ascii_digit() || c == ' '),
            c if PLAIN.contains(c) => {}
            _ => return true,
        }
    }
}

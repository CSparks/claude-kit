//! Whether `new RegExp(source)` takes `source`, for the sources that reach it: no lookaround, named group or `\p` (those
//! are refused before), in the lenient grammar a pattern with no `u` flag has.

use std::iter::Peekable;
use std::str::Chars;

type Source<'a> = Peekable<Chars<'a>>;

/// One member of a class, None inside for an escape such as `\d`, which bounds no range.
fn class_atom(source: &mut Source) -> Option<Option<u32>> {
    match source.next()? {
        '\\' => Some(match source.next()? {
            'd' | 'D' | 's' | 'S' | 'w' | 'W' => None,
            'b' => Some(8),
            'f' => Some(12),
            'n' => Some(10),
            'r' => Some(13),
            't' => Some(9),
            'v' => Some(11),
            '0' => Some(0),
            'x' | 'u' | 'c' | '1'..='9' => None,
            other => Some(u32::from(other)),
        }),
        other => Some(Some(u32::from(other))),
    }
}

/// The class after its `[`; false when it is not closed or a range runs backwards.
fn class(source: &mut Source) -> bool {
    if source.peek() == Some(&'^') {
        source.next();
    }
    loop {
        if source.peek() == Some(&']') {
            source.next();
            return true;
        }
        let Some(from) = class_atom(source) else { return false };
        if source.peek() != Some(&'-') {
            continue;
        }
        source.next();
        if source.peek() == Some(&']') {
            continue;
        }
        let Some(to) = class_atom(source) else { return false };
        if from.zip(to).is_some_and(|(from, to)| from > to) {
            return false;
        }
    }
}

fn number(source: &mut Source) -> Option<u64> {
    let mut found: Option<u64> = None;
    while let Some(digit) = source.peek().and_then(|c| c.to_digit(10)) {
        source.next();
        found = Some(found.unwrap_or(0).saturating_mul(10).saturating_add(u64::from(digit)));
    }
    found
}

/// The bounds of a `{n}`, `{n,}` or `{n,m}` after its `{`, leaving `source` past it; None when the brace is a plain
/// character.
fn braces(source: &mut Source) -> Option<(u64, Option<u64>)> {
    let mut ahead = source.clone();
    let from = number(&mut ahead)?;
    let mut to = Some(from);
    if ahead.peek() == Some(&',') {
        ahead.next();
        to = number(&mut ahead);
    }
    if ahead.next() != Some('}') {
        return None;
    }
    *source = ahead;
    Some((from, to))
}

pub fn is_valid(pattern: &str) -> bool {
    let mut source = pattern.chars().peekable();
    let mut open = 0usize;
    let mut repeatable = false;
    while let Some(c) = source.next() {
        let quantifier = match c {
            '*' | '+' | '?' => true,
            '{' => match braces(&mut source) {
                Some((from, to)) if to.is_some_and(|to| from > to) => return false,
                Some(_) => true,
                None => false,
            },
            _ => false,
        };
        if quantifier {
            if !repeatable {
                return false;
            }
            if source.peek() == Some(&'?') {
                source.next();
            }
            repeatable = false;
            continue;
        }
        repeatable = true;
        match c {
            '\\' => match source.next() {
                None => return false,
                Some('b' | 'B') => repeatable = false,
                Some(_) => {}
            },
            '[' => {
                if !class(&mut source) {
                    return false;
                }
            }
            '(' => {
                open += 1;
                repeatable = false;
                if source.peek() == Some(&'?') {
                    source.next();
                    if source.next() != Some(':') {
                        return false;
                    }
                }
            }
            ')' => {
                let Some(left) = open.checked_sub(1) else { return false };
                open = left;
            }
            '|' | '^' | '$' => repeatable = false,
            _ => {}
        }
    }
    open == 0
}

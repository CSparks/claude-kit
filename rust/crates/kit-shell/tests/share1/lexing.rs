//! The lexer, its spans and the segment readings.

use kit_shell::js;
use kit_shell::redirection_operator::belongs_to_redirection;
use kit_shell::shell_lexer::{lex, Ambiguity, LexOptions, Lexed, Token, TokenKind};
use kit_shell::shell_lexer_spans::{self as spans, Heredoc};
use kit_shell::shell_segments::*;
use serde_json::{json, Value};

use super::each;

fn token(t: &Token) -> Value {
    let kind = match t.kind {
        TokenKind::Word => {
            return json!({"kind": "word", "raw": t.raw, "value": t.value, "literal": t.literal, "start": t.start,
                "end": t.end, "redirect": t.redirect});
        }
        TokenKind::Comment => return json!({"kind": "comment", "start": t.start, "end": t.end}),
        TokenKind::Redirect => return json!({"kind": "redirect", "op": t.op, "start": t.start, "end": t.end}),
        TokenKind::Heredoc => return json!({"kind": "heredoc", "op": t.op, "start": t.start, "end": t.end}),
        TokenKind::Op => "op",
        TokenKind::Open => "open",
        TokenKind::Close => "close",
    };
    json!({"kind": kind, "op": t.op, "start": t.start, "end": t.end, "depth": t.depth})
}

fn ambiguity(a: &Option<Ambiguity>) -> Value {
    a.as_ref().map_or(Value::Null, |a| json!({"reason": a.reason, "at": a.at, "span": a.span}))
}

fn lexed(l: Lexed) -> Value {
    let marks: Vec<Value> = l
        .marks
        .iter()
        .map(|m| match m.command {
            Some(command) => json!({"reason": m.reason, "at": m.at, "command": command}),
            None => json!({"reason": m.reason, "at": m.at}),
        })
        .collect();
    json!({"tokens": l.tokens.iter().map(token).collect::<Vec<_>>(), "marks": marks, "ambiguity": ambiguity(&l.ambiguity)})
}

fn parts(list: &[Segment]) -> Value {
    list.iter().map(|p| json!({"text": p.text, "after": p.after})).collect()
}

fn heredoc(h: Option<Heredoc>) -> Value {
    h.map_or(Value::Null, |h| {
        json!({"word": js::string(&h.word), "dash": h.dash, "end": h.end, "quoted": h.quoted, "escaped": h.escaped})
    })
}

fn indexes(units: &[u16], found: impl Fn(usize) -> bool) -> Vec<usize> {
    (0..units.len()).filter(|&i| found(i)).collect()
}

pub fn answer(name: &str, s: &str) -> Option<Value> {
    let units = js::units(s);
    let at = |c: u8| indexes(&units, |i| js::is(&units, i, c));
    Some(match name {
        "lex" => each(|shell| lexed(lex(s, LexOptions::shell(shell)))),
        "lexFlat" => each(|shell| lexed(lex(s, LexOptions { shell, flat: true, blind: false }))),
        "lexBlind" => lexed(lex(s, LexOptions { blind: true, ..LexOptions::default() })),
        "redirection" => indexes(&units, |i| js::is(&units, i, b'|') || js::is(&units, i, b'&'))
            .into_iter()
            .map(|i| Value::Bool(belongs_to_redirection(&units, i)))
            .collect(),
        "heredocDelimiter" => {
            // matchAll steps past each `<<` it finds.
            let mut found = Vec::new();
            let mut i = 0;
            while i < units.len() {
                if js::starts_with(&units, i, "<<") {
                    found.push(heredoc(spans::heredoc_delimiter(&units, i)));
                    i += 2;
                } else {
                    i += 1;
                }
            }
            Value::Array(found)
        }
        "hereString" => at(b'@')
            .into_iter()
            .filter(|&i| spans::opens_here_string(&units, i))
            .map(|i| {
                spans::here_string(&units, i)
                    .map_or(Value::Null, |h| json!({"end": h.end, "body": js::string(&h.body)}))
            })
            .collect(),
        "holdsQuote" => indexes(&units, |i| js::starts_with(&units, i, "$("))
            .into_iter()
            .map(|i| Value::Bool(spans::ReadAhead::default().holds_quote(&units, i, b'\\')))
            .chain(at(b'`').into_iter().map(|i| Value::Bool(spans::backtick_holds_quote(&units, i))))
            .collect(),
        // The JavaScript reads no shell; `bash` is what an unnamed caller there gets for heredocs.
        "inertText" => json!(inert_text(s, "bash")),
        "segments" => each(|shell| {
            let out = segments(s, shell);
            json!({"parts": parts(&out.parts), "ambiguous": out.ambiguous(), "ambiguity": ambiguity(&out.ambiguity),
                "text": out.text})
        }),
        "blindSegments" => parts(&blind_segments(s)),
        "tokens" => json!(shell_tokens(s)),
        "dequoted" => json!(shell_tokens(s).iter().map(|t| dequoted(t)).collect::<Vec<_>>()),
        "unquoteSpans" => json!(unquote_spans(s)),
        "args" => json!(shell_args(s)),
        _ => return None,
    })
}

//! Code a line hands node, python or perl by -e or -c, a heredoc or a here-string, refused when it may write through a
//! path the check cannot read (hooks/lib/given-code-writes.mjs). Script files are not judged here. A filled-in value
//! refuses only in code that holds a write call. Stricter than the JavaScript (KIT-D217): a method name joined as the
//! code runs refuses, and code glued to its flag is judged.

use std::sync::LazyLock;

use regex::Regex;

use crate::hits::shell_write_scan::patterns::fs_write;
use crate::inert::heredoc_split::{split_heredocs, HeredocBody};
use crate::inert::inert_spans::{segments_of, LineSegment};
use crate::shell_lexer::{lex, LexOptions, Token, TokenKind};

use super::fed_code_writes::{
    filled_in, from_runner, interpreter_name, is_interpreter_word, joins_a_name, judged, reads_program, IsSource,
};
use super::interpreter_flags::{form_of, Form};
use super::pattern;
use super::temp_argv_writes::temp_argv_proven;

const HERE_STRING: &str = "<<<";

static EXPANDS: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$[A-Za-z0-9_{(]|`"));

/// The code one segment hands its interpreter.
struct Handed<'a> {
    name: String,
    code: String,
    /// The shell may fill a value into it.
    filled: bool,
    token: Option<&'a Token>,
}

fn handed_to<'a>(segment: &LineSegment<'a>, heredocs: &[HeredocBody]) -> Vec<Handed<'a>> {
    let words = from_runner(segment);
    let Some((lead, args)) = words.split_first() else { return Vec::new() };
    let name = interpreter_name(lead);
    if !is_interpreter_word(&name) {
        return Vec::new();
    }
    let form = |arg: &Token| match arg.value.starts_with('-') {
        true => form_of(&name, &arg.value).into_code(),
        false => None,
    };
    let mut handed: Vec<Handed> = args
        .iter()
        .filter_map(|arg| {
            let code = form(arg)??;
            Some(Handed { name: name.clone(), code, filled: filled_in(&arg.raw), token: None })
        })
        .collect();
    if let Some(flag) = args.iter().position(|arg| form(arg) == Some(None)) {
        handed.extend(args.get(flag + 1).map(|code| {
            Handed { name, code: code.value.clone(), filled: filled_in(&code.raw), token: Some(code) }
        }));
        return handed;
    }
    if !reads_program(&words) {
        return handed;
    }
    let here = segment.tokens.iter().position(|t| t.op == HERE_STRING);
    let word = here.and_then(|at| segment.tokens.get(at + 1)).filter(|t| t.kind == TokenKind::Word);
    let strung = word.map(|w| Handed { name: name.clone(), code: w.value.clone(), filled: filled_in(&w.raw), token: None });
    let from = segment.tokens.first().map_or(0, |t| t.start);
    let to = segment.tokens.last().map_or(0, |t| t.end);
    let bodies = heredocs.iter().filter(|doc| doc.operator.0 >= from && doc.operator.0 < to).map(|doc| Handed {
        name: name.clone(),
        code: doc.body.clone(),
        filled: !doc.quoted && EXPANDS.is_match(&doc.body),
        token: None,
    });
    handed.extend(strung.into_iter().chain(bodies));
    handed
}

/// Empty, or why the code may write source.
pub fn given_write_trigger(command: &str, shell: &str, is_source: IsSource) -> String {
    let heredocs = split_heredocs(command, shell).map(|split| split.heredocs).unwrap_or_default();
    let lexed = lex(command, LexOptions::shell(shell));
    for segment in segments_of(&lexed.tokens) {
        for handed in handed_to(&segment, &heredocs) {
            let proven = handed.token.filter(|_| shell == "bash").and_then(|token| temp_argv_proven(command, token));
            let mut why = if joins_a_name(&handed.code) {
                "fed code calls a method whose name it joins as it runs"
            } else {
                judged(proven.as_deref().unwrap_or(&handed.code), &handed.name, is_source)
            };
            if why.is_empty() && handed.filled && fs_write(&handed.code).is_some() {
                why = "code that writes holds a value the shell fills in";
            }
            if !why.is_empty() {
                return why.strip_prefix("fed ").map_or_else(|| why.to_string(), |rest| format!("given {rest}"));
            }
        }
    }
    String::new()
}

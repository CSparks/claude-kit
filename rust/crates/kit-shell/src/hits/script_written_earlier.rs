//! Whether another part of the same command may write the shell script a segment runs. The scan reads a script as it is on
//! disk before the command runs, so a script that any other segment touches, in any position, is refused as unreadable.
//!
//! A segment touches the script when one of its words is the script, shares its file name, holds the name, is a folder above
//! it, is a variable or glob left open, or resolves through links to the same file, whatever the segment's lead. The segment
//! that runs the script touches it only through its own output redirect. A `cd` into a literal directory that exists, among
//! the cds that open the command, touches nothing.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use regex::Regex;

use super::scan_types::{Ancestor, ScanContext};
use super::script_alias::{alias_of, script_identity, ScriptIdentity};
use crate::inert::prose_segments::runs_text;
use crate::inert::shell_variables::expand_variables;
use crate::inert::shell_variables::Values;
use crate::js;
use crate::shell_cwd::{command_cwd, is_directory};
use crate::shell_lexer::{lex, LexOptions, Token, TokenKind};
use crate::shell_segments::{segments, to_path};
use crate::targets::printer_substitutions::substitution_bodies;

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// `cd <literal dir>`, the directory in one of three groups.
fn literal_cd() -> String {
    let bare = format!(r#"{}'"$`*?\[<>|&;(){{}}\\"#, js::SPACE_CLASS);
    format!(r#"cd[ \t]+(?:'([^'$`*?\[]+)'|"([^"$`*?\[\\]+)"|([^{bare}\-][^{bare}]*))"#)
}

static OPENING_CD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(r"^[{}]*{}[ \t]*(&&|;|\r?\n)", js::SPACE_CLASS, literal_cd()))
});
static CD_ALONE: LazyLock<Regex> = LazyLock::new(|| {
    let s = js::SPACE_CLASS;
    pattern(&format!(r"^[{s}]*{}[{s}]*$", literal_cd()))
});

fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

fn is_assignment(word: &str) -> bool {
    let name = word.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
    name > 0 && !word.as_bytes()[0].is_ascii_digit() && word.as_bytes().get(name) == Some(&b'=')
}

/// One segment as the search for the script reads it.
struct Read {
    text: String,
    vars: Values,
    cwd: String,
    /// The segment that runs the script.
    running: bool,
    /// An opening `cd`.
    moves: bool,
}

struct World<'c, 'a> {
    script: String,
    identity: ScriptIdentity,
    ctx: &'c ScanContext<'a>,
}

fn touches(word: &str, world: &World, cwd: &str) -> bool {
    let env = world.ctx.options.env;
    let open = |w: &str| w.contains(['$', '`', '*', '?', '[']);
    let name = js::drop_path(&world.script).into_owned();
    if word.starts_with('-') {
        let value = word.find('=').map_or("", |at| &word[at + 1..]);
        return word.contains(['\\', '/'])
            || word.contains(&name)
            || open(word)
            || (!value.is_empty() && alias_of(value, &world.identity, cwd, env));
    }
    let w = slashed(word);
    w == world.script
        || js::drop_path(&w) == name
        || w.contains(&name)
        || open(&w)
        || alias_of(&w, &world.identity, cwd, env)
}

/// True when the segment only sets variables: no command runs and no file opens.
fn assigns_only(tokens: &[Token]) -> bool {
    let exported = tokens.first().is_some_and(|t| t.kind == TokenKind::Word && t.value == "export");
    let all = if exported { &tokens[1..] } else { tokens };
    !all.is_empty() && all.iter().all(|t| t.kind == TokenKind::Word && is_assignment(&t.value))
}

/// True when every command of every substitution in the segment touches nothing.
fn substitutions_inert(segment: &Read, world: &World) -> bool {
    let shell = world.ctx.options.shell.as_str();
    substitution_bodies(&segment.text).iter().all(|body| {
        let inner = segments(body, shell);
        !inner.ambiguous()
            && inner.parts.iter().enumerate().all(|(i, part)| {
                let cwd = command_cwd(body, &segment.cwd, Some(i), shell, world.ctx.options.env);
                let part = Read { text: part.text.clone(), vars: segment.vars.clone(), cwd, running: false, moves: false };
                !touched(&part, world)
            })
    })
}

fn touched(segment: &Read, world: &World) -> bool {
    if segment.moves {
        return false;
    }
    if runs_text(&segment.text) && !substitutions_inert(segment, world) {
        return true;
    }
    let shell = world.ctx.options.shell.as_str();
    let text = expand_variables(&segment.text, Some(&segment.vars), shell);
    let tokens = lex(&text, LexOptions::shell(shell)).tokens;
    if assigns_only(&tokens) {
        return false;
    }
    tokens.iter().enumerate().filter(|(_, t)| t.kind == TokenKind::Word).any(|(i, token)| {
        let output = i > 0 && tokens[i - 1].kind == TokenKind::Redirect && tokens[i - 1].op.contains('>');
        (output || !segment.running) && touches(&token.value, world, &segment.cwd)
    })
}

/// How many of the command's first segments are a `cd` into a directory that exists, each resolved from the one before.
fn opening_moves(ctx: &ScanContext) -> usize {
    let mut cwd = ctx.start_dir.clone();
    let mut rest = ctx.raw;
    let mut count = 0;
    while let Some(found) = OPENING_CD.captures(rest) {
        let (Some(whole), Some(end)) = (found.get(0), found.get(4)) else { break };
        rest = &rest[whole.end()..];
        // `;;` closes a case clause.
        if end.as_str() == ";" && rest.starts_with(';') {
            break;
        }
        let Some(dir) = (1..=3).find_map(|group| found.get(group)) else { break };
        cwd = jspath::resolve(Style::native(), &cwd, &[&to_path(dir.as_str(), ctx.options.env)]);
        if !is_directory(&cwd) {
            break;
        }
        count += 1;
    }
    count
}

/// Every segment of the command, the outer commands' first.
fn all_segments(ctx: &ScanContext) -> Vec<Read> {
    let moving = ctx.at.min(opening_moves(ctx));
    let outer = ctx.options.ancestors.iter().map(|found| Read {
        text: found.text.clone(),
        vars: found.vars.clone(),
        cwd: found.cwd.clone(),
        running: false,
        moves: found.moves,
    });
    let own = ctx.parts.parts.iter().enumerate().map(|(i, part)| Read {
        text: part.text.clone(),
        vars: ctx.vars.clone(),
        cwd: command_cwd(ctx.raw, &ctx.start_dir, Some(i), &ctx.options.shell, ctx.options.env),
        running: i == ctx.at,
        moves: i < moving && CD_ALONE.is_match(&part.text),
    });
    outer.chain(own).collect()
}

/// The segments a nested scan treats as outer: the one that runs the script keeps its words, minus the substitutions it holds.
pub fn ancestry(ctx: &ScanContext) -> Vec<Ancestor> {
    let bare = |text: String| {
        substitution_bodies(&text).iter().fold(text.clone(), |rest, body| rest.replacen(body.as_str(), "", 1))
    };
    all_segments(ctx)
        .into_iter()
        .map(|read| Ancestor {
            text: if read.running { bare(read.text) } else { read.text },
            vars: read.vars,
            cwd: read.cwd,
            moves: read.moves,
        })
        .collect()
}

/// True when another segment may write or touch the script; `script` is the word as the command names it.
pub fn written_earlier(script: &str, ctx: &ScanContext) -> bool {
    let world = World {
        script: slashed(script),
        identity: script_identity(script, &ctx.options.cwd, ctx.options.env),
        ctx,
    };
    all_segments(ctx).iter().any(|segment| touched(segment, &world))
}

//! `said_lines <command> <most> <out> <transcript folder>…`: up to `most` command lines of each verb from real sessions,
//! newest file first, each once, as JSON lists of words. A line whose words the shell would still change (a variable, a substitution) is left out.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

use kit_shell::shell_lexer::{lex, LexOptions, Token, TokenKind};
use serde_json::Value;

/// The shell command of each tool call in one transcript line.
fn commands(line: &str) -> Vec<String> {
    let Ok(entry) = serde_json::from_str::<Value>(line) else { return Vec::new() };
    let blocks = entry["message"]["content"].as_array().cloned().unwrap_or_default();
    blocks.iter().filter(|block| block["name"] == "Bash").filter_map(|block| block["input"]["command"].as_str().map(str::to_string)).collect()
}

/// The words of a segment that starts with `name` and holds nothing but plain words.
fn words(segment: &[Token], name: &str) -> Option<Vec<String>> {
    let is_plain = |token: &Token| token.kind == TokenKind::Word && !token.redirect && (token.raw.starts_with('\'') || !token.raw.contains(['$', '`', '*', '~']));
    let kept: Vec<&Token> = segment.iter().filter(|token| token.kind != TokenKind::Redirect && !token.redirect).collect();
    (kept.first()?.value == name && kept.iter().all(|token| is_plain(token))).then(|| kept.iter().map(|token| token.value.clone()).collect())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [name, most, out, folders @ ..] = args.as_slice() else { panic!("said_lines <command> <most> <out> <folder>…") };
    let most: usize = most.parse().expect("a count");
    let entries = folders.iter().flat_map(|folder| std::fs::read_dir(folder).expect("a folder")).flatten();
    let mut files: Vec<PathBuf> = entries.map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|kind| kind == "jsonl")).collect();
    files.sort_by_key(|path| std::cmp::Reverse(path.metadata().and_then(|meta| meta.modified()).ok()));
    let (mut seen, mut out) = (HashSet::new(), std::fs::File::create(out).expect("the output"));
    let mut of_verb: HashMap<String, usize> = HashMap::new();
    let marks = [format!("{name} "), format!("\"{name}")];
    for file in files {
        for line in BufReader::new(std::fs::File::open(file).expect("a transcript")).lines().map_while(Result::ok) {
            if !line.contains("\"Bash\"") || !marks.iter().any(|mark| line.contains(mark)) {
                continue;
            }
            for command in commands(&line) {
                let lexed = lex(&command, LexOptions::shell("bash"));
                if lexed.ambiguity.is_some() {
                    continue;
                }
                for found in lexed.tokens.split(|token| token.kind == TokenKind::Op).filter_map(|segment| words(segment, name)) {
                    let verb = found.get(1).cloned().unwrap_or_default();
                    let held = of_verb.entry(verb).or_insert(0);
                    if *held < most && seen.insert(found.clone()) {
                        *held += 1;
                        writeln!(out, "{}", Value::from(found)).expect("written");
                    }
                }
            }
        }
    }
}

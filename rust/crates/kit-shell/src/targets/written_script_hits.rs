//! The hits of a script one command line writes and then runs. The file does not exist when the hook runs: its text is
//! a heredoc body or the quoted words of a redirecting command. A segment that names the path, as anything but an output
//! redirect target, and runs an interpreter, a shell or the file runs that text. A glob or unresolved name matches every
//! written file; a copy of a written file is one. Heredocs the splitter cannot read, beside a runner, make the raw line
//! judged whole.

mod words;

use std::collections::HashSet;
use std::sync::LazyLock;

use fancy_regex::Regex as FancyRegex;

use super::code_fed_hits::{span_of, unread_hit};
use super::fancy;
use crate::hits::scan_types::{segment_of, with_from, Ambiguous, Hit, ScanOptions};
use crate::hits::shell_write_scan::{blind_write, scan_all_shell_writes};
use crate::inert::heredoc_split::split_heredocs;
use crate::inert::inert_code_body::proven_inert;
use crate::inert::shell_variables::{assigned_values, expand_variables};
use crate::shell_cwd::command_cwd;
use crate::shell_segments::Segments;

use words::{pipeline_units, reads_file, run_kinds, with_copies, words_of, written_scripts};

static RUNNER: LazyLock<FancyRegex> = LazyLock::new(|| {
    let lead = r"^[\t\n\x0B\x0C\r ]*(?:\.{0,2}/|~)";
    fancy(&format!("{}|{}|{}|{lead}", words::python(), words::node(), words::shell()))
});
static HEREDOC: LazyLock<FancyRegex> = LazyLock::new(|| fancy(r"<<(?!<)"));

fn unread_line(raw: &str, parts: &Segments, options: &ScanOptions, start_dir: &str) -> Vec<Hit> {
    let runs = parts.parts.iter().any(|p| !p.text.contains("<<") && RUNNER.is_match(&p.text).unwrap_or(true));
    if !runs || !HEREDOC.is_match(raw).unwrap_or(true) {
        return Vec::new();
    }
    let code = options.policy.code_hit(raw);
    let mut hits: Vec<Hit> = code.into_iter().map(|found| with_from(found, |_| start_dir.to_string())).collect();
    let trigger = blind_write(options, raw, start_dir, None);
    if !trigger.is_empty() {
        let unread = Ambiguous {
            reason: "a heredoc the scan cannot read exactly, and a command that runs an interpreter, a shell or a file"
                .to_string(),
            at: 0,
            span: span_of(raw),
            trigger,
        };
        hits.push(unread_hit(options.policy, &unread));
    }
    hits
}

/// The hits of the scripts `raw` writes and runs; `parts` are the line's segments, `options.cwd` where it starts.
pub fn written_script_hits(raw: &str, parts: &Segments, options: &ScanOptions) -> Vec<Hit> {
    let start_dir = options.cwd.as_str();
    let shell = options.shell.as_str();
    let env = options.env;
    let read = split_heredocs(raw, shell);
    let mut hits = if read.is_some() { Vec::new() } else { unread_line(raw, parts, options, start_dir) };
    let assigned = assigned_values(parts, shell);
    let words: Vec<_> =
        parts.parts.iter().enumerate().map(|(i, p)| words_of(&p.text, assigned.get(i), shell)).collect();
    let units = pipeline_units(parts);
    let heredocs = read.map(|split| split.heredocs).unwrap_or_default();
    let scripts = with_copies(written_scripts(parts, shell, &heredocs), &words, &units);
    if scripts.is_empty() {
        return hits;
    }
    let mut seen = HashSet::new();
    for index in 0..parts.parts.len() {
        let dir = command_cwd(raw, start_dir, Some(index), shell, env);
        let unit = units.iter().find(|unit| unit.contains(&index));
        let unit_text: Vec<&str> =
            unit.into_iter().flatten().map(|&member| parts.parts[member].text.as_str()).collect();
        let unit_text = unit_text.join(" | ");
        for (which, script) in scripts.iter().enumerate() {
            if script.segment == Some(index) {
                continue;
            }
            let resolved = expand_variables(&script.path, assigned.get(index), shell);
            let kinds = if reads_file(&words[index], &resolved) {
                run_kinds(&unit_text, &words[index], &resolved)
            } else {
                Vec::new()
            };
            if kinds.is_empty() || !seen.insert(format!("{which}:{dir}:{}", kinds.join(","))) {
                continue;
            }
            let code = options.policy.code_hit(&script.body);
            hits.extend(code.into_iter().map(|found| with_from(found, |_| dir.clone())));
            if kinds.iter().all(|&kind| kind != "shell" && proven_inert(&script.body, kind)) {
                continue;
            }
            let mut inner = options.clone();
            inner.cwd.clone_from(&dir);
            inner.code_fed = false;
            inner.outer = None;
            let found = scan_all_shell_writes(&script.body, &inner);
            let from = |hit: &Hit| command_cwd(&script.body, &dir, segment_of(hit), shell, env);
            hits.extend(found.into_iter().map(|hit| with_from(hit, from)));
        }
    }
    hits
}

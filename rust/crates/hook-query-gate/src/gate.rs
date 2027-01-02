//! The gate's walk over the segments of one call (the `main` of hooks/query-gate.mjs).

use std::sync::LazyLock;

use hook_core::{Answer, Call, Verdict};
use kit_base::jspath::{self, Style};
use kit_base::paths::{adopted, git_root};
use kit_shell::command_lead::from_command_word;
use kit_shell::command_leads::command_leads;
use kit_shell::git_subcommand::git_command;
use kit_shell::js;
use kit_shell::judges::redirect_operands::without_redirects;
use kit_shell::judges::search_log::log_search;
use kit_shell::judges::search_outside::resolved_segments;
use kit_shell::judges::search_shape::classify_calls;
use kit_shell::judges::store_search::{file_operands, is_item_path};
use kit_shell::shell_cwd::read_cwd_each;
use kit_shell::shell_lexer::reason;
use kit_shell::shell_segments::{segments, shell_of_tool, shell_tokens, AMBIGUOUS_MESSAGE};
use kit_store::exclusions::{exclude_footer, path_excluded};
use regex::Regex;
use serde_json::{json, Map, Value};
use tree_changes::{call_only_reads, read_note};

use crate::awk_program::awk_tool;
use crate::grep_tool_command::grep_tool_command;
use crate::index_answerable::Place;
use crate::judge::{is_store, Block, SEARCH};
use crate::literal_loops::{follow, OpenLoop};
use crate::loop_search::loop_file_variable;
use crate::mixed_read::reads_run_beside;
use kit_shell::line_reader::unnested;
use kit_shell::shell_segments::Segment;
use crate::one_file_search::fed_file;
use crate::pipe_tree_search::{piped_tree_msg, piped_tree_search};
use crate::scripted_edit::scripted_edit;
use crate::text::{base_name, before_outer_closer, pattern, slashed, unquote};

/// The id an error of the whole hook is filed under.
pub const FAULT_CHECK: &str = "search-shape";
const DISCOVERY: &str = "source-discovery";
/// The id of a search or line read of one named file.
const ONE_FILE: &str = "one-file-search";

static CD_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(?:^|[{S};&|(])(?:cd|pushd|set-location|sl)(?-u:\b)"));
static READ_TOOL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:cat|head|tail|type|get-content|gc)$"));

/// What one call of the hook judges.
pub struct Gate<'a> {
    pub call: &'a Call,
    pub root: String,
    pub q: String,
    pub graph: String,
    /// Every segment of the call: a block names the segment that wrote the file it searches.
    pub command: String,
    /// The Grep tool's own fields, its pattern read from here and not back out of the rendered `rg` line.
    pub grep_input: Option<&'a Map<String, Value>>,
    /// Where the judged segment runs: the session's directory, or the one an earlier `cd` of the command chose.
    pub segment_cwd: String,
    /// The loops the judged segment stands in, the innermost last.
    pub open_loops: Vec<OpenLoop>,
    /// A shell command proven to only read runs with a note instead of being refused.
    pub notes_reads: bool,
}

/// The line a reading command gets in place of each rule's refusal.
fn note_line(rule: &str) -> &'static str {
    match rule {
        "one-file-search" => "Ran as asked. Next time the Read tool shows a file's lines, and `q code <text> --dir <file>` searches one.",
        "store-grep" => "Ran as asked. Next time `q show <id>` reads a work item, and `q fts <terms>` searches the store.",
        "registry-grep" => "Ran as asked. Next time `q code <text> --registry <crate-version>` searches a dependency.",
        _ => "Ran as asked. Next time `q code <text> --path <dir>` searches a folder.",
    }
}

fn command_of(call: &Call) -> Result<String, &'static str> {
    let input = call.payload.tool_input();
    if call.payload.tool_name() == "Grep" {
        return Ok(grep_tool_command(input));
    }
    match input.get("command") {
        None | Some(Value::Null | Value::Bool(false)) => Ok(String::new()),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Ok(String::new()),
        Some(_) => Err("the command of the call is not text"),
    }
}

fn leads_search(command: &str) -> bool {
    command_leads(command)
        .iter()
        .any(|lead| SEARCH.is_match(&lead.tool) || (lead.tool == "git" && git_command(&lead.args).sub == "grep"))
}

/// The item file a segment names, "" when none: only a named item FILE feeds a piped search.
fn reads_item_file(segment: &str) -> String {
    let words = shell_tokens(segment);
    let tool = base_name(words.first().map_or("", String::as_str));
    if !READ_TOOL.is_match(&tool) && tool != "sed" {
        return String::new();
    }
    file_operands(&tool, words.get(1..).unwrap_or_default())
        .into_iter()
        .find(|a| is_store(a) && is_item_path(a))
        .unwrap_or_default()
}

/// A segment's tool and words with its redirections out.
pub fn command_words(segment: &str) -> (String, Vec<String>) {
    let mut words = without_redirects(&shell_tokens(before_outer_closer(segment)));
    let tool = if words.is_empty() { String::new() } else { awk_tool(base_name(&words.remove(0))) };
    (tool, words)
}

impl Gate<'_> {
    pub fn process_cwd(&self) -> &str {
        &self.call.cwd
    }

    pub fn place(&self) -> Place<'_> {
        Place { q: &self.q, root: &self.root, cwd: &self.segment_cwd, process_cwd: self.process_cwd() }
    }

    /// The classified search of one segment, or of the Grep tool's input.
    pub fn call_of(&self, segment: &str) -> Option<Map<String, Value>> {
        let rows = match self.grep_input {
            Some(input) => classify_calls("Grep", &Value::Object(input.clone())),
            None => classify_calls("Bash", &json!({ "command": segment })),
        };
        rows.into_iter().next().and_then(|row| match row {
            Value::Object(map) => Some(map),
            _ => None,
        })
    }

    /// The pattern of the classified search, None when it has none.
    pub fn pattern_of(&self, segment: &str) -> Option<String> {
        self.call_of(segment)?.get("pattern")?.as_str().filter(|p| !p.is_empty()).map(str::to_string)
    }

    fn log(&self, event: &str, rule: &str, searched: &str) {
        let mut row = Map::new();
        row.insert("event".into(), event.into());
        row.insert("rule".into(), rule.into());
        row.extend(self.call_of(searched).unwrap_or_default());
        log_search(&self.root, &row, &self.call.env, self.call.clock);
    }

    /// One refusal naming every rule the call breaks, each with its accepted form; a passing answer when it breaks none.
    fn refuse(&self, broken: &[(Block, String)], parts: &[Segment], read_at: &[usize]) -> Answer {
        let Some((first, searched)) = broken.first() else { return Answer::pass() };
        if self.runs_with_note() || self.reads_beside(broken, parts, read_at) {
            return self.note(first.id, searched);
        }
        let mut text = String::new();
        for (block, searched) in broken {
            self.log("blocked", block.id, searched);
            if !text.is_empty() {
                text.push_str("\nThe same call also breaks another rule:");
            }
            text.push_str(&block.msg);
            text.push_str(&exclude_footer(block.id, &self.call.transcript()));
        }
        Answer::refuse(text)
    }

    /// Asked only where a refusal stands: the proof reads the whole line again.
    fn runs_with_note(&self) -> bool {
        self.notes_reads && call_only_reads(self.call)
    }

    /// Only reads of named files are broken rules, and each reads only (KIT-T2736).
    fn reads_beside(&self, broken: &[(Block, String)], parts: &[Segment], read_at: &[usize]) -> bool {
        self.notes_reads
            && self.call.payload.tool_name() == "Bash"
            && broken.iter().all(|(block, _)| block.id == ONE_FILE)
            && reads_run_beside(parts, read_at, &self.call.kit_root, &self.call.env.home_dir())
    }

    fn note(&self, rule: &str, searched: &str) -> Answer {
        self.log("noted", rule, searched);
        read_note(self.call, &self.root, rule, note_line(rule))
    }

    /// True when a path-like word of the segment is excluded from `id` by a config glob.
    fn excluded(&self, id: &str, segment: &str) -> bool {
        js::split_space(segment)
            .filter(|t| !t.starts_with('-') && t.contains(['\\', '/', '.']))
            .any(|t| path_excluded(&self.root, id, unquote(t)))
    }

    /// The repo-relative `.ai/...` directory `cwd` is, "" otherwise.
    fn store_base(&self, cwd: &str) -> String {
        let Some((root, cwd)) = jspath::realpath(&self.root).zip(jspath::realpath(cwd)) else { return String::new() };
        let rel = slashed(&kit_shell::inert::guard::relative(&root, &cwd));
        if rel == ".ai" || rel.starts_with(".ai/") { rel } else { String::new() }
    }

    fn walk(&mut self) -> Verdict {
        let shell = shell_of_tool(self.call.payload.tool_name());
        let mut parts = segments(&self.command, shell);
        let mut judged = self.command.clone();
        // A closing backtick before a quote is reported as an escape.
        let nested = |why: &str| [reason::QUOTE_IN_SUBSTITUTION, reason::ESCAPE].contains(&why);
        if shell == "bash" && parts.ambiguity.as_ref().is_some_and(|found| nested(found.reason)) {
            let plain = unnested(&self.command).map(|line| (segments(&line, shell), line));
            if let Some((read, line)) = plain.filter(|(read, _)| !read.ambiguous()) {
                (parts, judged) = (read, line);
            }
        }
        if let Some(found) = parts.ambiguity.as_ref().filter(|_| leads_search(&parts.text)) {
            return Ok(Answer::refuse(format!(
                "\nBLOCKED: a search command cannot be judged (retrieval gate). {AMBIGUOUS_MESSAGE}\n  Ambiguous span: {} at character {}, near \"{}\".\n  A single-quoted pattern is never ambiguous in either shell: grep -E 'test result|\"quoted\"|FAILED'.\n{}",
                found.reason,
                found.at,
                found.span,
                exclude_footer(DISCOVERY, &self.call.transcript())
            )));
        }
        let ambiguous = parts.ambiguous();
        // The first block of each rule the call breaks, with the segment that broke it.
        let mut broken: Vec<(Block, String)> = Vec::new();
        // Every segment refused for reading a named file, not only the first.
        let mut read_at = Vec::new();
        let laundered = if ambiguous { None } else { piped_tree_search(&parts.parts) };
        if let Some(piped) = laundered.filter(|p| !self.excluded(DISCOVERY, &p.search)) {
            let exact = self.code_line(&piped.search, &[])?;
            broken.push((Block { id: DISCOVERY, msg: piped_tree_msg(&piped, &exact, &self.q) }, piped.search.clone()));
        }
        let resolved = if ambiguous { Vec::new() } else { resolved_segments(&parts, shell) };
        // Where each segment runs, read from the line once; a line with no `cd` runs where the session is.
        let folders = if CD_WORD.is_match(&judged) {
            read_cwd_each(&judged, &parts.parts, self.process_cwd(), shell, &self.call.env)
        } else {
            Vec::new()
        };
        let (mut folder, mut base) = (self.call.cwd.clone(), String::new());
        // The item file and the source file the previous segment read, so a piped search filters it.
        let (mut from_item, mut from_file) = (String::new(), String::new());
        let mut loops = Vec::new();
        let mut previous = String::new();
        for (at, segment) in parts.parts.iter().enumerate() {
            let text = resolved.get(at).unwrap_or(&segment.text);
            // A loop or conditional body (`do tail -n 1 f`) is judged from its command word.
            let c = js::trim(from_command_word(js::trim(text))).to_string();
            if c.is_empty() {
                continue;
            }
            if let Some(here) = folders.get(at) {
                if at == 0 || *here != folder {
                    folder.clone_from(here);
                    base = self.store_base(&folder);
                }
                self.segment_cwd.clone_from(&folder);
            }
            follow(&mut self.open_loops, &c);
            let piped = segment.after == "|";
            let opened = loop_file_variable(&c, if piped { &previous } else { "" });
            previous.clone_from(&c);
            if let Some(opened) = opened {
                loops.push(opened);
            } else if c == "done" {
                loops.pop();
            }
            let fed = if piped && !from_item.is_empty() && leads_search(&c) {
                Some(Block { id: "store-grep", msg: self.store_msg(&c, Some(&from_item)) })
            } else if piped && !from_file.is_empty() {
                self.fed_verdict(&c, &from_file)
            } else {
                None
            };
            let verdict = match fed {
                Some(block) => Some(block),
                // A later segment that cannot be judged never lifts the refusal already found.
                None => match self.judge(&c, piped, &base, &loops) {
                    Ok(found) => found,
                    Err(_) if !broken.is_empty() => None,
                    Err(error) => return Err(error),
                },
            };
            from_item = reads_item_file(&c);
            let (tool, args) = command_words(&c);
            from_file = fed_file(&tool, &args, self.process_cwd()).filter(|f| !is_store(f)).unwrap_or_default();
            if let Some(block) = verdict {
                if !self.excluded(block.id, &c) {
                    if block.id == ONE_FILE {
                        read_at.push(at);
                    }
                    if !broken.iter().any(|(held, _)| held.id == block.id) {
                        broken.push((block, c));
                    }
                }
            }
        }
        if !broken.is_empty() && self.grep_input.is_none() {
            let env = &self.call.env;
            let edit = parts.parts.iter().find_map(|segment| scripted_edit(&segment.text, &self.command, env).map(|block| (block, segment.text.clone())));
            broken.extend(edit.filter(|(block, segment)| !self.excluded(block.id, segment)));
        }
        Ok(self.refuse(&broken, &parts.parts, if ambiguous { &[] } else { &read_at }))
    }
}

/// Judges one call; `notes_reads` lets a shell command that only reads run.
pub fn run(call: &Call, notes_reads: bool) -> Verdict {
    let command = js::trim(&command_of(call)?).to_string();
    if command.is_empty() {
        return Ok(Answer::pass());
    }
    let root = git_root(call.work_dir(), &call.env);
    if !adopted(&root) {
        return Ok(Answer::pass());
    }
    let script = |name: &str| jspath::join(Style::native(), &[&call.kit_root, "scripts", name]);
    let grep_input = (call.payload.tool_name() == "Grep").then(|| call.payload.tool_input());
    let (q, graph, segment_cwd) = (script("q.mjs"), script("code-graph.mjs"), call.cwd.clone());
    let notes_reads = notes_reads && grep_input.is_none();
    Gate { call, root, q, graph, command, grep_input, segment_cwd, open_loops: Vec::new(), notes_reads }.walk()
}

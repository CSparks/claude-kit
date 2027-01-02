//! The rules one segment is judged by (the `judge` of hooks/query-gate.mjs).

use std::sync::LazyLock;

use hook_core::CheckError;
use kit_base::jspath::{is_absolute, resolve, Style};
use kit_shell::git_subcommand::git_command;
use kit_shell::js;
use kit_shell::judges::redirect_operands::without_redirects;
use kit_shell::shell_segments::{shell_of_tool, shell_tokens, to_path, unquote_spans};
use kit_shell::temp_variables::expand_temp_variable;
use kit_shell::judges::search_outside::{targets_outside_repos, unresolved_target_note};
use kit_shell::judges::search_targets::{search_paths, targets_only_files};
use kit_shell::judges::store_search::{file_operands, has_glob, is_item_path, is_pattern_search};
use regex::Regex;

use crate::awk_program::awk_tool;
use crate::gate::{command_words, Gate};
use crate::git_grep_revision::{revision_msg, RevisionSearch};
use crate::index_answerable::index_equivalent;
use crate::literal_loops::readings;
use crate::loop_search::{loop_search_msg, looped_search, Loop};
use crate::one_file_messages::{one_file_msg, read_file_msg, Refused};
use crate::one_file_search::{exempt_files, fed_read, fed_search, one_file_search, reads_one_file, Found};
use crate::pipe_tree_search::targets_only_scratch;
use crate::registry_target::registry_target;
use crate::text::{base_name, before_outer_closer, home_path, pattern, positionals, slashed, unquote};

/// Text tools that read or search file content.
pub static SEARCH: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:grep|egrep|fgrep|rg|ag|ack|sed|[gmn]?awk|findstr|select-string|sls)$"));
static READ: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:cat|head|tail|type|get-content|gc)$"));
/// Anything in the `.ai` work store. A store folder named bare counts at the start of a word only.
static STORE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r#"(?i)\.ai[\\/]|(?:^|[{S}"'=\\/])\.ai(?:$|[{S}"'])|(?:^|[{S}"'=])\.?[\\/]?(?:tickets|decisions|inbox|questions|notes)[\\/]"#,
        r#"|[\\/]projects[\\/][^\\/{S}"']+[\\/](?:tickets|decisions|inbox|questions|notes)[\\/]|(?-u:\b)(?:ROADMAP|DECISIONS)\.md(?-u:\b)"#
    ))
});
static RECURSIVE_FLAG: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?:^|[{S}])(?:-[A-Za-z]*[rR][A-Za-z]*|--recursive|--include(?-u:\b)|--include-dir(?-u:\b))"));
static FILEISH: LazyLock<Regex> = LazyLock::new(|| pattern(r"\.[A-Za-z0-9]{1,6}$"));
static ENV_ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_][A-Za-z0-9_]*="));
static WORKFLOW_DATA: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?i)(?:^|[\\/{S}"'=])(?:\.ai|claude-kit-data)(?:[\\/]|$)"#));
static STORE_ROOT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[\\/])\.ai[\\/]?$"));
static ABSOLUTE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:[A-Za-z]:)?[\\/]"));
static QUOTED_SPAN: LazyLock<Regex> = LazyLock::new(|| pattern(r#""[^"]*"|'[^']*'"#));
static GLOB_FLAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:--glob|--iglob|--include|-g)$"));
static GLOB_INLINE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:--glob|--iglob|--include)=({DOT}*)$"));
static TREE_OPERAND: LazyLock<Regex> = LazyLock::new(|| pattern(r"[*?]|/$"));
static PS_RECURSE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)s-recurse"));
static INCLUDE_EXT: LazyLock<Regex> =
    LazyLock::new(|| pattern(r#"(?i)(?:--include|--glob|-g)[{S}]*[={S}]?["']?\*(\.[A-Za-z0-9]+)["']?"#));
static TYPE_NAME: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)(?:-t|--type)[{S}]+([A-Za-z0-9]+)"));
static GLOB_EXT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\*(\.[A-Za-z0-9]+)(?-u:\b)"));

/// Extensions whose module graph code-graph resolves: a grep q cannot answer exactly still has an answer there.
const IMPORT_GRAPH_EXTS: &[&str] = &[".js", ".mjs", ".cjs", ".ts", ".mts", ".cts", ".jsx", ".tsx", ".vue", ".svelte", ".rs"];
const OTHER_TYPES: &[&str] = &[
    "rust", "wgsl", "glsl", "hlsl", "py", "python", "c", "cpp", "go", "java", "kotlin", "swift", "ruby", "sh", "bash", "fish", "toml",
    "yaml",
];
const SCRIPT_TYPES: &[&str] = &["js", "javascript", "ts", "typescript"];

/// A refusal of one segment.
pub struct Block {
    pub id: &'static str,
    pub msg: String,
}

pub fn is_store(text: &str) -> bool {
    STORE.is_match(text)
}

/// True when every extension the command hints at lies outside the module graph. No hint keeps the block.
fn targets_only_other_extensions(command: &str) -> bool {
    let mut found: Vec<String> = INCLUDE_EXT.captures_iter(command).map(|m| m[1].to_lowercase()).collect();
    for m in TYPE_NAME.captures_iter(command) {
        let kind = m[1].to_lowercase();
        if OTHER_TYPES.contains(&kind.as_str()) {
            let ext = match kind.as_str() {
                "python" => "py",
                "bash" => "sh",
                "rust" => "rs",
                other => other,
            };
            found.push(format!(".{ext}"));
        }
        if SCRIPT_TYPES.contains(&kind.as_str()) {
            found.push(".js".to_string());
        }
    }
    found.extend(GLOB_EXT.captures_iter(command).map(|m| m[1].to_lowercase()));
    !found.is_empty() && !found.iter().any(|e| IMPORT_GRAPH_EXTS.contains(&e.as_str()))
}

/// The values of a search's glob options: they scope it like a path does.
fn glob_values(argv: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (i, a) in argv.iter().enumerate() {
        if let Some(inline) = GLOB_INLINE.captures(a) {
            found.push(unquote(&inline[1]).to_string());
        } else if let Some(value) = argv.get(i + 1).filter(|v| GLOB_FLAG.is_match(a) && !v.is_empty()) {
            found.push(unquote(value).to_string());
        }
    }
    found
}

/// The words of one segment: its tool, what follows it and what kind of call that is.
struct Words<'a> {
    command: &'a str,
    tool: String,
    /// The words after the tool word, after `git grep` for a git grep.
    argv: Vec<String>,
    git_grep: bool,
}

impl Words<'_> {
    fn is_search(&self) -> bool {
        SEARCH.is_match(&self.tool) || self.git_grep
    }

    fn is_read(&self) -> bool {
        READ.is_match(&self.tool)
    }

    fn is_powershell_search(&self) -> bool {
        self.tool == "select-string" || self.tool == "sls"
    }

    /// The operands a search names, with a glob option's value and the store folder a `cd` chose; the whole segment for
    /// any other tool.
    fn naming(&self, base: &str) -> String {
        if !self.is_search() || self.is_powershell_search() {
            return self.command.to_string();
        }
        let mut operands: Vec<String> = search_paths(&self.argv, self.git_grep).iter().map(|a| in_base(base, a)).collect();
        let bare = !base.is_empty() && operands.is_empty();
        operands.extend(glob_values(&self.argv));
        if bare {
            operands.push(format!("{base}/"));
        }
        operands.join(" ")
    }
}

fn in_base(base: &str, operand: &str) -> String {
    if !base.is_empty() && !ABSOLUTE.is_match(operand) { format!("{base}/{operand}") } else { operand.to_string() }
}

/// What a shell still expands in a path, so where it leads is not known.
const UNSETTLED: [char; 5] = ['$', '`', '%', '<', '('];

impl Gate<'_> {
    /// True when every file the call reads through these names is exempt: the temp variable and the loops around the
    /// segment are read as the shell reads them, and a name anything is left to expand in is not.
    fn names_exempt_files(&self, files: &[String]) -> bool {
        let (cwd, env) = (&self.segment_cwd, &self.call.env);
        let shell = shell_of_tool(self.call.payload.tool_name());
        let read = files.iter().flat_map(|file| readings(&unquote_spans(file), &self.open_loops, &self.command));
        let read: Vec<String> = read.map(|file| to_path(&expand_temp_variable(&file, &self.command, shell, env), env)).collect();
        let settled = read.iter().all(|file| !file.starts_with('~') && !file.contains(UNSETTLED));
        let full: Vec<String> = read.iter().map(|file| resolve(Style::native(), cwd, &[file])).collect();
        !full.is_empty() && settled && exempt_files(&full, &self.root, cwd, env)
    }

    /// The block for a search a one-file search names or a pipe feeds; None when its files are exempt.
    fn one_file_verdict(&self, command: &str, found: Found, read: bool) -> Option<Block> {
        let (cwd, env) = (&self.segment_cwd, &self.call.env);
        let home = env.home_dir();
        let named: Vec<String> = found.files.iter().map(|file| home_path(file, &self.command, &home)).collect();
        // After a `cd` the files are resolved against the directory it chose, so the printed line works from anywhere.
        let moved = cwd != self.process_cwd();
        let full: Vec<String> = if moved { named.iter().map(|f| slashed(&resolve(Style::native(), cwd, &[&to_path(f, env)]))).collect() } else { named.clone() };
        let files = if moved { full.clone() } else { found.files.clone() };
        if self.grep_input.is_some() || exempt_files(&full, &self.root, cwd, env) || self.names_exempt_files(&named) {
            return None;
        }
        let searched = found.pattern.clone().or_else(|| self.pattern_of(command));
        let note = unresolved_target_note(&files);
        let refused = Refused { found: Found { files, pattern: searched, ..found }, command, chain: &self.command, named, place: self.place() };
        let msg = if read { read_file_msg(&refused, env) } else { one_file_msg(&refused, env) };
        Some(Block { id: "one-file-search", msg: msg + &note })
    }

    /// The block for a segment that searches or line-reads the one file the previous segment fed.
    pub fn fed_verdict(&self, segment: &str, file: &str) -> Option<Block> {
        let (tool, args) = command_words(segment);
        let searched = fed_search(&tool, &args, file, self.process_cwd()).and_then(|f| self.one_file_verdict(segment, f, false));
        searched.or_else(|| fed_read(&tool, &args, file, self.process_cwd()).and_then(|f| self.one_file_verdict(segment, f, true)))
    }

    fn revision(&self, command: &str, argv: &[String]) -> String {
        let call = self.call_of(command).unwrap_or_default();
        let search = RevisionSearch {
            command,
            pattern: call.get("pattern").and_then(|p| p.as_str()),
            regex: call.get("shape").and_then(|s| s.as_str()) == Some("regex"),
            args: argv,
            q: &self.q,
            cwd: &self.segment_cwd,
        };
        revision_msg(&search, &self.call.env)
    }

    /// Rule 1: the work store is q's to search. One named file, read or grepped, passes; an item file is read only.
    fn store_rule(&self, words: &Words, naming: &str, base: &str) -> Option<Block> {
        let is_find = matches!(words.tool.as_str(), "find" | "get-childitem" | "gci");
        let redirected = QUOTED_SPAN.replace_all(words.command, " ");
        let is_store_write = words.is_read() && (redirected.contains('>') || redirected.contains("<<"));
        if !(words.is_search() || words.is_read() || is_find) || !is_store(naming) || is_store_write {
            return None;
        }
        let named = if base.is_empty() { positionals(&words.argv) } else { file_operands(&words.tool, &words.argv) };
        let named: Vec<String> = named.iter().map(|a| in_base(base, a)).collect();
        let files: Vec<&String> = named.iter().filter(|a| is_store(a) && FILEISH.is_match(a) && !STORE_ROOT.is_match(a)).collect();
        let one_named =
            !is_find && !RECURSIVE_FLAG.is_match(words.command) && files.len() == 1 && !has_glob(files[0]);
        let item = named.iter().find(|a| is_store(a) && is_item_path(a));
        let searches_item = item.is_some() && is_pattern_search(&words.tool, &words.argv, words.git_grep);
        (!one_named || searches_item).then(|| Block { id: "store-grep", msg: self.store_msg(words.command, item.map(String::as_str)) })
    }

    /// Rule 2: discovery over the source tree belongs to the index and the code graph. `Ok(Some(None))` allows the
    /// segment outright, `Ok(None)` leaves it to the later rules.
    fn tree_rule(&self, words: &Words) -> Result<Option<Option<Block>>, CheckError> {
        let (command, argv, env) = (words.command, &words.argv, &self.call.env);
        let cwd = self.process_cwd();
        let args: Vec<&String> = argv.iter().filter(|a| !a.starts_with('-')).collect();
        // PowerShell parameters are whole names, so the bundled-flag test would read `-Pattern` as `-r`.
        let powershell = words.is_powershell_search();
        let paths = search_paths(argv, words.git_grep);
        let one_file = if powershell { args.iter().any(|a| FILEISH.is_match(a)) } else { targets_only_files(&paths, cwd) };
        let one_file = one_file
            || (if powershell { targets_only_scratch(&args) } else { targets_only_scratch(&paths) })
            || targets_outside_repos(&paths, &self.root, cwd, env)
            || (!powershell && self.names_exempt_files(&paths));
        let recursive = if powershell {
            PS_RECURSE.is_match(command) || args.iter().any(|a| TREE_OPERAND.is_match(a))
        } else {
            RECURSIVE_FLAG.is_match(command)
                || matches!(words.tool.as_str(), "rg" | "ag" | "ack")
                || words.git_grep
                || paths.iter().any(|p| has_glob(p))
        };
        // A crate directory looks like a file (`rapier3d-0.25.1`), so it is judged first.
        if let Some(dependency) = recursive.then(|| registry_target(command)).flatten() {
            return Ok(Some(Some(Block { id: "registry-grep", msg: self.registry_msg(command, dependency.spec.as_deref()) })));
        }
        if !recursive || one_file {
            return Ok(None);
        }
        if js::split_space(command).map(unquote).any(|t| !t.is_empty() && !t.starts_with('-') && WORKFLOW_DATA.is_match(t)) {
            return Ok(Some(None));
        }
        let exact = index_equivalent(command, self.place(), false);
        let unresolved = unresolved_target_note(&paths);
        let revised = if words.git_grep { self.revision(command, argv) } else { String::new() };
        let discovery = |msg: String| Ok(Some(Some(Block { id: "source-discovery", msg })));
        if !revised.is_empty() {
            return discovery(revised);
        }
        if let Some(exact) = exact {
            return discovery(self.index_msg(command, &exact.q) + &unresolved);
        }
        // No exact index answer: allowed, unless the target is a directory `q code --dir` scans whole.
        if self.unindexed_dir(&paths)?.is_none() && targets_only_other_extensions(command) {
            return Ok(Some(None));
        }
        discovery(self.graph_msg(command, &paths)? + &unresolved)
    }

    /// The block for one simple command, None to allow it. `piped` means it reads the previous command's output, `base`
    /// is the `.ai/...` directory it runs in.
    pub fn judge(&self, segment: &str, piped: bool, base: &str, loops: &[Loop]) -> Result<Option<Block>, CheckError> {
        let segment = before_outer_closer(segment);
        let (mut tool, mut tokens) = {
            let mut words = without_redirects(&shell_tokens(segment));
            let prefix = words.iter().take_while(|w| ENV_ASSIGNMENT.is_match(w) || *w == "env").count();
            words.drain(..prefix);
            if words.is_empty() {
                return Ok(None);
            }
            let first = words.remove(0);
            (awk_tool(base_name(&first)), words)
        };
        let mut command = segment.to_string();
        let mut piped = piped;
        // xargs feeds stdin as file names to its command: that command reads files, so it is judged un-piped.
        if tool == "xargs" {
            let flags = tokens.iter().take_while(|t| t.starts_with('-')).count();
            tokens.drain(..flags);
            if tokens.is_empty() {
                return Ok(None);
            }
            command = tokens.join(" ");
            tool = awk_tool(base_name(&tokens.remove(0)));
            piped = false;
        }
        let git = (tool == "git").then(|| git_command(&tokens)).filter(|g| g.sub == "grep");
        let git_grep = git.is_some();
        let words = Words { command: &command, tool, argv: git.map_or(tokens, |g| g.args), git_grep };
        let c = words.command;
        // A loop variable that ranges over files makes a search of the whole set, one grep per file.
        let looped = words.is_search().then(|| looped_search(&words.tool, &words.argv, loops)).flatten();
        if let Some(found) = looped.filter(|_| !self.names_exempt_files(&file_operands(&words.tool, &words.argv))) {
            return Ok(Some(if is_store(&found.list) {
                Block { id: "store-grep", msg: self.store_msg(c, None) }
            } else {
                Block { id: "source-discovery", msg: loop_search_msg(c, found, self.pattern_of(c).as_deref(), &self.q) }
            }));
        }
        // A piped search or read naming no file filters the previous command's output.
        if piped && (words.is_search() || words.is_read()) && filters_output(&words) {
            return Ok(None);
        }
        let naming = words.naming(base);
        if let Some(block) = self.store_rule(&words, &naming, base) {
            return Ok(Some(block));
        }
        if words.is_search() {
            if let Some(decided) = self.tree_rule(&words)? {
                return Ok(decided);
            }
        }
        // Rule 3: a pattern search of one named file is `q code --dir`'s.
        if words.is_search() && !is_store(&naming) {
            let found = one_file_search(&words.tool, &words.argv, git_grep, self.process_cwd());
            if let Some(block) = found.and_then(|found| self.one_file_verdict(c, found, false)) {
                let revised = if git_grep { self.revision(c, &words.argv) } else { String::new() };
                return Ok(Some(if revised.is_empty() { block } else { Block { id: block.id, msg: revised } }));
            }
        }
        // Rule 4: a line-range read of one named file is the Read tool's.
        if (words.is_read() || words.tool == "sed" || words.tool == "awk") && !is_store(&naming) {
            let found = reads_one_file(&words.tool, &words.argv, self.process_cwd());
            return Ok(found.and_then(|found| self.one_file_verdict(c, found, true)));
        }
        Ok(None)
    }

    /// The directory among `paths` that the index does not cover: build output or another checkout.
    pub fn unindexed_dir<'p>(&self, paths: &'p [String]) -> Result<Option<&'p String>, CheckError> {
        let (root, cwd) = self.real_places()?;
        let mut judge = kit_broker::build_output::BuildOutputJudge::new(&root, Default::default(), &self.call.env);
        let style = Style::native();
        Ok(paths.iter().find(|p| {
            if p.is_empty() || has_glob(p) {
                return false;
            }
            let rel = kit_shell::inert::guard::relative(&root, &resolve(style, &cwd, &[p]));
            rel.starts_with("..") || is_absolute(style, &rel) || judge.is_output(&rel)
        }))
    }
}

/// True when the unquoted words name no file: patterns carry slashes, so quoted spans are dropped first, and the first
/// bare word of a search is its pattern.
fn filters_output(words: &Words) -> bool {
    let unquoted = QUOTED_SPAN.replace_all(words.command, " ");
    let after: Vec<String> = js::split_space(&unquoted).skip(1).map(str::to_string).collect();
    let after = if words.git_grep { git_command(&after).args } else { after };
    let bare = after.iter().filter(|a| !a.starts_with('-'));
    !bare.skip(usize::from(!words.is_read())).any(|a| a.contains(['\\', '/']))
}

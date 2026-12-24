//! The refusal texts of the store and tree rules, and the exact `q` line each names (hooks/query-gate.mjs).

use std::sync::LazyLock;

use hook_core::CheckError;
use hook_file_rules::code_graph_families::families;
use kit_base::jspath::{self, is_absolute, resolve, Style};
use kit_shell::inert::guard::relative;
use kit_shell::judges::store_search::{has_glob, item_equivalent};
use kit_store::agent_gate_guide::{use_store, use_tree};
use regex::Regex;

use crate::gate::Gate;
use crate::grep_tool_note::{grep_tool_lines, targeted_look_lines};
use crate::index_answerable::{path_arg, quote};
use crate::registry_target::registry_line;
use crate::text::{pattern, slashed, trunc};

static TERM: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9A-Za-z_.-]+$"));
static ALTERNATION: LazyLock<Regex> = LazyLock::new(|| pattern(r"\\?\|"));
static EXACT_LABEL: LazyLock<Regex> = LazyLock::new(|| pattern(r"^Exact equivalent:[{S}]+"));

const MAX_SCOPE_PATHS: usize = 4;
const TARGETED_FILE: &str = "A targeted look at ONE file: the Read tool, or `q code <text> --dir <file>` (a Bash grep of it is blocked too).";

fn quoted_pattern(text: &str) -> String {
    if TERM.is_match(text) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

fn exact_command(lines: &[String]) -> String {
    lines.first().map_or_else(String::new, |line| EXACT_LABEL.replace(line, "").into_owned())
}

fn exact(command: String) -> Vec<String> {
    vec![format!("Exact equivalent:  {command}"), String::new()]
}

fn lines(text: &[&str]) -> Vec<String> {
    text.iter().map(ToString::to_string).collect()
}

impl Gate<'_> {
    /// The session's repo root and directory as the disk spells them.
    pub fn real_places(&self) -> Result<(String, String), CheckError> {
        let real = |path: &str| jspath::realpath(path).ok_or_else(|| CheckError::from(format!("cannot resolve the path {path}")));
        Ok((real(&self.root)?, real(self.process_cwd())?))
    }

    /// The grep's concrete path operands as `--path` flags; a glob or a path outside the repo is left out.
    fn scope_flags(&self, paths: &[String]) -> Result<String, CheckError> {
        let (root, cwd) = self.real_places()?;
        let style = Style::native();
        Ok(paths
            .iter()
            .filter(|p| !p.is_empty() && !has_glob(p))
            .map(|p| slashed(&relative(&root, &resolve(style, &cwd, &[p]))))
            .filter(|r| !r.is_empty() && !r.starts_with("..") && !is_absolute(style, r))
            .take(MAX_SCOPE_PATHS)
            .map(|r| format!(" --path {}", path_arg(&r)))
            .collect())
    }

    /// The `q fts` line for the blocked search: its terms, ready to run.
    fn fts_line(&self, segment: &str) -> Vec<String> {
        let Some(searched) = self.pattern_of(segment) else { return Vec::new() };
        let terms: Vec<&str> = ALTERNATION.split(&searched).collect();
        let q = &self.q;
        if terms.len() > 1 && terms.iter().all(|t| TERM.is_match(t)) {
            exact(format!("node \"{q}\" fts {} --any", terms.join(" ")))
        } else {
            exact(format!("node \"{q}\" fts {}", quoted_pattern(&searched)))
        }
    }

    /// The `q code` line for the blocked search: its pattern, scope and regex flag.
    pub fn code_line(&self, segment: &str, paths: &[String]) -> Result<Vec<String>, CheckError> {
        let call = self.call_of(segment).unwrap_or_default();
        let Some(searched) = self.pattern_of(segment) else { return Ok(Vec::new()) };
        let quoted = quoted_pattern(&searched);
        let regex = if call.get("shape").and_then(|s| s.as_str()) == Some("regex") { " --regex" } else { "" };
        let q = &self.q;
        if let Some(dir) = self.unindexed_dir(paths)? {
            return Ok(exact(format!(
                "node \"{q}\" code {quoted}{regex} --dir {}   (a log, build-output or other-checkout directory: q scans it on demand)",
                quote(dir)
            )));
        }
        let scope = self.scope_flags(paths)?;
        let hint = if scope.is_empty() { "   (add --lang L --path P as needed)" } else { "" };
        Ok(exact(format!("node \"{q}\" code {quoted}{regex}{scope}{hint}")))
    }

    pub fn store_msg(&self, segment: &str, item_path: Option<&str>) -> String {
        let q = &self.q;
        let show = item_path.and_then(|path| item_equivalent(path, q));
        let fts = self.fts_line(segment);
        let mut out = lines(&["", "BLOCKED: searching the .ai work store with a text tool."]);
        out.extend([format!("  {}", trunc(segment)), String::new(), use_store(show.as_deref(), Some(&exact_command(&fts)), q), String::new()]);
        match &show {
            Some(show) => out.extend(exact(show.clone())),
            None => out.extend(fts),
        }
        out.extend([
            "Query the work graph instead — it knows the links/history a grep is blind to:".to_string(),
            format!("  node \"{q}\" governing <path>     # OPEN tickets/decisions governing a file"),
            format!("  node \"{q}\" trail <id>           # walk UP an id to its governing decisions/origin"),
            format!("  node \"{q}\" show <id> [<id> ...] # items, whole, by id (several ids: one call, no loop)"),
            format!("  node \"{q}\" fts <terms...>       # full-text search title+body across stores"),
            format!("  node \"{q}\" open [scope]         # open items (todo|doing|review)"),
            format!("  node \"{q}\" show <id> > <scratch file>   # a long item: write it out, then Read the file or scan it with node"),
            format!("  node \"{q}\" inbox [scope]        # untriaged captures, with age + file path"),
            format!("  node \"{q}\" confirmations        # captures aged past the confirmation threshold"),
            format!("  node \"{q}\" doc-trail <id>       # an item's history, newest first"),
            format!("  node \"{q}\" --help               # the full query surface"),
        ]);
        out.extend(lines(&[
            "",
            "This gate is the enforcement, not memory. (Read the q output, not the files.)",
            "If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it. Never",
            "silently fall back to grep (KIT-T236).",
            "For ONE specific config/state file (e.g. config.yml, SESSION.md), or one item file read whole, use the",
            "Read tool — q does not index config/state. A glob or a pattern search is q's, never a text tool.",
            "",
        ]));
        out.join("\n")
    }

    pub fn registry_msg(&self, segment: &str, spec: Option<&str>) -> String {
        let grep_tool = self.grep_input.is_some();
        let searched = self.pattern_of(segment);
        let mut out = lines(&["", "BLOCKED: grepping dependency sources (cargo registry / vendor dir) — q searches one crate directly."]);
        out.push(format!("  {}", trunc(segment)));
        out.extend(grep_tool_lines(grep_tool));
        out.extend([
            String::new(),
            "Same hits, ranked and compact, with absolute paths (--limit 0 for all):".to_string(),
            format!("  {}", registry_line(spec, searched.as_deref(), &self.q)),
            String::new(),
        ]);
        out.push(
            if spec.is_some_and(|s| !s.is_empty()) {
                "Add --lang rust --regex -i -w -C 2 as needed; q sym <name> --registry … lists definitions."
            } else {
                "Name the crate: --registry <crate-version> (rapier3d-0.25.1), or a bare <crate> when Cargo.lock pins one version."
            }
            .to_string(),
        );
        out.push(if grep_tool { targeted_look_lines(true).remove(0) } else { TARGETED_FILE.to_string() });
        out.extend(lines(&["If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it (KIT-T236).", ""]));
        out.join("\n")
    }

    pub fn index_msg(&self, segment: &str, equivalent: &str) -> String {
        let (q, grep_tool) = (&self.q, self.grep_input.is_some());
        let mut out = lines(&["", "BLOCKED: grepping the source tree — the code index answers this exactly."]);
        out.extend([format!("  {}", trunc(segment)), String::new(), use_tree(Some(equivalent), q)]);
        out.extend(grep_tool_lines(grep_tool));
        out.extend([
            String::new(),
            "Same hits, ranked and compact (definitions first, 40 lines by default; --limit 0 for all):".to_string(),
            format!("  {equivalent}"),
            String::new(),
            "Other index queries:".to_string(),
            format!("  node \"{q}\" sym <name> [--type fn,struct,impl,use,mod]   definitions / impls / uses / mod tree"),
            format!("  node \"{q}\" file <substring|glob>                        find files by path"),
            format!("  node \"{q}\" code <text> --kind ticket|doc|config         tickets, docs and configs, same surface"),
            String::new(),
            if grep_tool { targeted_look_lines(true).remove(0) } else { TARGETED_FILE.to_string() },
            format!("Logs, build output, gitignored or sibling-checkout files: node \"{q}\" code <text> --dir <path> [-c|-l] (any directory or file)."),
            "If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it (KIT-T236).".to_string(),
            String::new(),
        ]);
        out.join("\n")
    }

    pub fn graph_msg(&self, segment: &str, paths: &[String]) -> Result<String, CheckError> {
        let (graph, grep_tool) = (&self.graph, self.grep_input.is_some());
        let definition_langs = families().iter().map(|f| f.name).collect::<Vec<_>>().join(", ");
        let mut out = lines(&["", "BLOCKED: grepping the source tree to discover code."]);
        out.push(format!("  {}", trunc(segment)));
        out.push(String::new());
        out.push(use_tree(Some(&exact_command(&self.code_line(segment, paths)?)), &self.q));
        out.extend(grep_tool_lines(grep_tool));
        out.push(String::new());
        out.extend(self.code_line(segment, paths)?);
        out.extend([
            "Query the code graph FIRST — it resolves imports/symbols/surface without opening files:".to_string(),
            format!("  node \"{graph}\" --query importers-of <path>       # who imports X"),
            format!("  node \"{graph}\" --query defines <symbol>           # where Y is defined"),
            format!("  node \"{graph}\" --query surface <path>             # a module's public surface"),
            format!("  node \"{graph}\" --query duplicate-defines <symbol> # TWINS of Y — flags the superseded one"),
            format!("  node \"{graph}\" --query entry-points               # app roots (multi-root = two apps)"),
        ]);
        out.extend(lines(&[
            "",
            "If code-graph ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it.",
            "Falling back to grep instead of filing the failure is how the tool stays broken (KIT-T236).",
            "A non-zero exit with NOT-INDEXED / PATH-NOT-INDEXED means code-graph does not cover this repo/path",
            "(NOT \"no match\") — grep is then the correct tool, no bug to file (KIT-T272).",
            "",
            "Module-identity / \"X isn't showing / which file?\" → PROVENANCE FIRST, not runtime theories:",
            "  git log -- <path>   +   duplicate-defines / entry-points above   (KIT-T079).",
            "",
        ]));
        out.extend(targeted_look_lines(grep_tool));
        out.extend([
            String::new(),
            format!("NOTE: code-graph indexes definitions (defines / surface / duplicate-defines) for {definition_langs};"),
        ]);
        out.extend(lines(&[
            "import edges (importers-of) resolve for JS/TS relative imports and Rust modules and crates, framework",
            "submodules included. A grep scoped to other source (--include=*.py, --include=*.wgsl, -t go, etc.)",
            "that q code cannot answer exactly is ALLOWED (KIT-T085).",
            "",
        ]));
        Ok(out.join("\n"))
    }
}

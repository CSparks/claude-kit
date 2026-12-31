//! PreToolUse (Write|Edit): the write-time quality gate (hooks/pre-write.mjs). Code gets code checks, documents a
//! broken-link check, data and licence files none. A write that passes leaves a predicted entry in the accepted-writes
//! ledger; one in a repo is in the turn's writes ledger whether or not it passes.
//!
//! It starts nothing on its ordinary path: the ledgers and a submodule's superproject are read from the repo's files. git
//! starts only for an edit of a file another session's ledger holds.

mod code_view;
mod comments;
mod jsx_text;
mod lines;
mod overwrite;
mod placement;
mod post_edit;
mod report;
mod seed_choice;
mod style;
mod unchecked;

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::LazyLock;

use hook_core::{Answer, Call, Check, Verdict};
use hook_edit_rules::legacy::under_legacy;
use hook_file_rules::crate_folder_gate::crate_folder_violation;
use hook_file_rules::store_write_gate::store_write_violation;
use kit_base::identity::resolve_user;
use kit_base::jspath::{self, Style};
use kit_base::{local_files, local_path, paths};
use kit_broker::builds::broker_hand_edit::{hand_edit_warning, HandEdit};
use kit_shell::source_path::is_temp_path;
use kit_store::config::legacy_dir;
use kit_store::dispatch::limits::{file_length_verdict, FILE_HARD, FILE_SOFT, OVERSIZED_NET_GROWTH_ALLOWED};
use kit_store::exclusions::{exclude_footer, marker_excluded_lines, path_excluded, rel_for_glob, Excluded};
use kit_store::frameworks::block_once::first_sighting;
use kit_store::frameworks::turn_writes::{record_submodule_activity, record_turn_write};
use kit_store::registry::{read_registry, registry_path};
use kit_store::tool_writes::{record_predicted_write, writer_id};
use kit_store::write_policy::{forbidden_by, load_write_policy};
use regex::Regex;
use serde_json::Value;
use tree_changes::turns_of;

use crate::post_edit::{post_edit, PostEdit};
use crate::report::{blocked_text, warning_text, Finding};

pub const CHECK: &dyn Check = &PreWrite;

const DOC: &str = "md markdown mdx txt rst adoc";
/// Data, markup, plain CSS and patches: no logic source. Preprocessor stylesheets and TOML are judged apart.
const NOT_LOGIC: &str = "json jsonl yaml yml toml xml csv tsv tab psv log out ini cfg conf properties env caddy ron html htm xhtml svg css patch diff";
const PREPROCESSOR: &str = "scss sass less styl";
const JSX: &str = "jsx tsx";
const STRING_AWARE: &str = "js jsx mjs cjs ts tsx";

fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

static LICENSE_FILE: LazyLock<Regex> = LazyLock::new(|| rx(r"^(LICENSE|COPYING|NOTICE|AUTHORS)(\..*)?$"));
static INFRA: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)^(Dockerfile|Containerfile|Makefile|Procfile|Caddyfile|\.env)(\..*)?$"));
static DOC_LINK: LazyLock<Regex> = LazyLock::new(|| rx(r"\]\(([^)]+)\)"));
static EXTERNAL_LINK: LazyLock<Regex> = LazyLock::new(|| rx(r"^(https?://|mailto:|tel:|#|//|data:)"));

fn listed(list: &str, ext: &str) -> bool {
    list.split(' ').any(|e| e == ext)
}

pub struct PreWrite;

impl Check for PreWrite {
    fn name(&self) -> &'static str {
        "pre-write"
    }

    fn check_id(&self) -> &'static str {
        "quality"
    }

    fn run(&self, call: &Call) -> Verdict {
        let file = call.payload.file_path();
        if file.is_empty() {
            return Ok(Answer::pass());
        }
        let input = Value::Object(call.payload.tool_input().clone());
        let carried = ["content", "new_string"].iter().find_map(|key| input.get(*key).filter(|v| !v.is_null()));
        let content = carried.and_then(Value::as_str).unwrap_or("").to_string();
        let replay = call.payload.get("replay").filter(|v| v.is_object());
        let added: Option<HashSet<usize>> = replay
            .and_then(|r| r.get("lines"))
            .and_then(Value::as_array)
            .map(|lines| lines.iter().filter_map(Value::as_u64).filter_map(|n| usize::try_from(n).ok()).collect());
        let abs = jspath::resolve(Style::native(), &call.cwd, &[file]);
        // A network path is judged by what the payload carries, and read nowhere.
        let readable = local_path::is_local(&abs, Style::native());
        // Classified by the file the path leads to: `node_modules/../src/a.ts` is no vendored file.
        let norm = abs.replace('\\', "/");
        let mut gate = Gate {
            call,
            file,
            abs,
            readable,
            ext: paths::file_ext(&norm),
            norm,
            content,
            input,
            replay,
            added,
            root: String::new(),
            git_root: String::new(),
            post: OnceCell::new(),
            exclusions: RefCell::default(),
            said: String::new(),
            context: None,
        };
        Ok(gate.judge())
    }

    fn at_limit(&self, call: &Call) -> Answer {
        unchecked::record(call);
        Answer::pass()
    }
}

struct Gate<'a> {
    call: &'a Call,
    file: &'a str,
    abs: String,
    readable: bool,
    norm: String,
    ext: String,
    content: String,
    input: Value,
    replay: Option<&'a Value>,
    /// A replay judges a landed file at commit: the added lines only.
    added: Option<HashSet<usize>>,
    root: String,
    git_root: String,
    post: OnceCell<PostEdit>,
    exclusions: RefCell<HashMap<String, Rc<Excluded>>>,
    /// What the hook has written to standard error.
    said: String,
    context: Option<String>,
}

impl Gate<'_> {
    fn post(&self) -> &PostEdit {
        self.post.get_or_init(|| post_edit(&self.abs, &self.input, &self.content, self.readable))
    }

    /// What the ignore file and the markers exclude from a check, worked out once.
    fn excluded(&self, id: &str) -> Rc<Excluded> {
        if let Some(known) = self.exclusions.borrow().get(id) {
            return known.clone();
        }
        let found = Rc::new(self.read_exclusions(id));
        self.exclusions.borrow_mut().insert(id.to_string(), found.clone());
        found
    }

    fn read_exclusions(&self, id: &str) -> Excluded {
        let whole = Excluded { whole_file: true, ..Excluded::default() };
        if path_excluded(&self.root, id, self.file) {
            return whole;
        }
        let mut found = marker_excluded_lines(&self.content, id);
        if found.whole_file {
            return whole;
        }
        let post = self.post();
        let after = marker_excluded_lines(&post.text, id);
        if let Some(offset) = post.offset {
            found.lines.extend(after.lines.iter().filter_map(|line| line.checked_sub(offset)));
        }
        Excluded { whole_file: after.whole_file, ..found }
    }

    fn excluded_file(&self, id: &str) -> bool {
        self.excluded(id).whole_file
    }

    fn excluded_at(&self, id: &str, line: usize) -> bool {
        let excluded = self.excluded(id);
        excluded.whole_file || self.added.as_ref().is_some_and(|added| !added.contains(&line)) || excluded.lines.contains(&line)
    }

    fn footer(&self, id: &str) -> String {
        exclude_footer(id, &self.call.transcript())
    }

    fn refuse(&self, text: String) -> Answer {
        Answer::refuse(format!("{}{text}", self.said))
    }

    /// Whether the warnings differ from the last ones this writer had for the file, by more than a count.
    fn is_new_to_writer(&self) -> bool {
        let writer = writer_id(self.call.payload.session_id(), &self.call.agent());
        let said = self.said.replace(|c: char| c.is_ascii_digit(), "");
        first_sighting(&format!("pre-write|{writer}|{}", self.norm), &said, &self.call.env)
    }

    fn pass(&mut self) -> Answer {
        let is_told = !self.said.is_empty() && self.replay.is_none() && self.is_new_to_writer();
        let answer = if is_told { Answer::pass().warn(&self.said) } else { Answer::pass().note(&self.said) };
        match self.context.take() {
            Some(context) => answer.context(context),
            None => answer,
        }
    }

    fn judge(&mut self) -> Answer {
        let call = self.call;
        let agent = call.payload.text("agent_type");
        if let Some(text) = placement::scratch_only(agent, self.file, &call.cwd, &call.env) {
            return self.refuse(text);
        }
        // Vendored source and lockfiles are not judged, but they are written: the commit guard reads these records.
        if paths::is_vendored(&self.norm) || paths::is_lockfile(&self.norm) {
            self.locate();
            let predict = self.record_turn();
            let answer = self.pass();
            return self.note_written(answer, predict);
        }
        if self.readable {
            self.warn_of_retired_ignore();
        }
        let base = jspath::basename(Style::Posix, &self.norm).to_string();
        if LICENSE_FILE.is_match(&base) {
            return self.pass();
        }
        self.locate();
        let predict = self.record_turn();
        let answer = self.judge_file(&base, predict.as_deref());
        self.note_written(answer, predict)
    }

    fn locate(&mut self) {
        if self.readable {
            self.git_root = paths::git_root_of_file(&self.abs, &self.call.env);
        }
        self.root = if self.git_root.is_empty() { paths::project_root(&jspath::dirname(Style::native(), &self.abs)) } else { self.git_root.clone() };
    }

    /// Predicts the content of a write that passes.
    fn note_written(&self, answer: Answer, predict: Option<String>) -> Answer {
        let call = self.call;
        if let (false, Some(rel)) = (answer.is_refusal(), predict) {
            if !call.time_is_up() {
                let writer = writer_id(call.payload.session_id(), &call.agent());
                record_predicted_write(&turns_of(call), &self.git_root, &rel, Path::new(&self.abs), &self.input, &writer, call.clock.now_ms, &call.env);
            }
        }
        answer
    }

    fn warn_of_retired_ignore(&mut self) {
        let mut dir = jspath::dirname(Style::Posix, &self.norm);
        loop {
            if Path::new(&jspath::resolve(Style::native(), &self.call.cwd, &[&dir, ".claudekit-ignore"])).exists() {
                self.said.push_str(&format!(
                    "WARN [pre-write] legacy .claudekit-ignore found at {dir} — RETIRED (KIT-T057), no longer honored.\nMigrate to .claude-kit-ignore.yaml at the repo root — per-check globs, e.g.:\n  magic-numbers:\n    - \"src/**\"\nor, ONLY if every check truly must be off repo-wide:\n  \"*\":\n    - \"**\"\nThen delete .claudekit-ignore. Template: .claude-kit-ignore.yaml.example\n"
                ));
                return;
            }
            let parent = jspath::dirname(Style::Posix, &dir);
            if parent == dir {
                return;
            }
            dir = parent;
        }
    }

    /// Records the path in the turn's writes ledger before any check can refuse, so the commit gate knows what the
    /// turn authored; the repo-relative path the prediction is made for.
    fn record_turn(&mut self) -> Option<String> {
        let call = self.call;
        if self.git_root.is_empty() || call.env.non_empty("CLAUDE_KIT_BROKER_GATE").is_some() || self.replay.is_some() {
            return None;
        }
        let turns = turns_of(call);
        let session = call.payload.session_id();
        let rel = record_turn_write(&turns, &self.git_root, &self.abs, session, call.clock.now_ms, &call.env);
        record_submodule_activity(&turns, &self.git_root, session, &call.env);
        let edit = HandEdit {
            file: &self.abs,
            session_id: session,
            repo: Some(&self.git_root),
            cwd: &call.cwd,
            kit_root: &call.kit_root,
            now_ms: call.clock.now_ms,
            env: &call.env,
            turns: &turns,
        };
        if let Some(warning) = hand_edit_warning(&edit) {
            self.said.push_str(&warning);
        }
        Some(rel)
    }

    fn judge_file(&mut self, base: &str, rel: Option<&str>) -> Answer {
        if let Some(text) = self.forbidden() {
            return self.refuse(text);
        }
        if let Some(text) = rel.and_then(|rel| overwrite::refusal(self.call, self.file, &self.abs, &self.git_root, rel)) {
            if !self.excluded_file("unread-overwrite") {
                return self.refuse(text + &self.footer("unread-overwrite"));
            }
        }
        if under_legacy(&self.root, &legacy_dir(&self.root), self.file, &self.call.env) {
            return self.pass();
        }
        if let Some(text) = self.misplaced() {
            return self.refuse(text);
        }
        if listed(DOC, &self.ext) {
            self.check_links();
            return self.pass();
        }
        if self.ext == "toml" {
            let (violations, warnings) = self.comment_findings(&self.content);
            return self.finish(violations, warnings);
        }
        if listed(NOT_LOGIC, &self.ext) || INFRA.is_match(base) {
            return self.pass();
        }
        if listed(PREPROCESSOR, &self.ext) {
            if self.excluded_file("magic-numbers") {
                return self.pass();
            }
            let (violations, warnings) = style::check(&self.content, &self.ext, &|line| self.excluded_at("magic-numbers", line));
            return self.finish(violations, warnings);
        }
        self.check_code()
    }

    /// A file the project says must never be written: no other check matters, and no in-source marker lifts it.
    fn forbidden(&self) -> Option<String> {
        let entries = load_write_policy(&self.root);
        let found = forbidden_by(&entries, &self.root, &rel_for_glob(&self.root, &self.norm))?;
        if path_excluded(&self.root, "forbidden-path", self.file) {
            return None;
        }
        let banner = "!".repeat(78);
        let reason = if found.reason.is_empty() { "(none given)" } else { &found.reason };
        Some(format!(
            "\n{banner}\nBLOCKED: THIS FILE MUST NOT BE WRITTEN IN THIS PROJECT.\n  {}\n  matches write_policy.forbidden glob \"{}\" in .ai/config.yml\n  reason: {reason}\nDo not retry, rephrase, or route the change through another tool. If the request needs\nthis file, STOP and tell the maintainer what was asked and why it lands here.\nThe only exclusion is a path glob under `forbidden-path` in .claude-kit-ignore.yaml at the\nrepo root (check-id: forbidden-path). No in-source marker lifts this check.\n{banner}\n",
            self.file, found.glob
        ))
    }

    fn existed(&self) -> bool {
        match self.replay {
            Some(replay) => replay.get("existed").and_then(Value::as_bool).unwrap_or(false),
            None => self.readable && Path::new(&self.abs).exists(),
        }
    }

    /// The refusals about where the file is: crate folder, work store, pixel sizes, a new folder's header.
    fn misplaced(&self) -> Option<String> {
        let call = self.call;
        if !self.excluded_file("crate-folder") && self.readable {
            if let Some(folder) = crate_folder_violation(&self.abs, self.existed(), &call.cwd) {
                return Some(format!(
                    "\n  BLOCKED: {} would be the first file of {}, a folder the Cargo workspace {} takes as a member (members = \"{}\") with no Cargo.toml: every cargo command in the workspace would fail to load it, for every writer, until the folder is removed.\n    Write the crate's Cargo.toml first (with its src/lib.rs or src/main.rs in the same message), then the rest.\n{}",
                    self.file, folder.rel, folder.workspace, folder.member, self.footer("crate-folder")
                ));
            }
        }
        if !self.excluded_file("store-write") {
            if let Some(found) = store_write_violation(self.file, self.existed(), Some(&self.input)) {
                let exact = found.exact.as_ref().map(|e| format!("  This edit changes {}; run instead: {}\n", e.part, e.command)).unwrap_or_default();
                let verbs = if found.exact.is_some() { "Every verb" } else { "Use" };
                return Some(format!(
                    "\nBLOCKED: hand write into the .ai store ({}): {}.\n{exact}  {verbs}: {}\n{}",
                    found.rel, found.why, found.command, self.footer("store-write")
                ));
            }
        }
        if !self.excluded_file("ui-pixel-literal") {
            // It names one line, so a replay shows it the added lines alone.
            let shown = match &self.added {
                Some(added) => self.content.split('\n').enumerate().map(|(i, l)| if added.contains(&(i + 1)) { l } else { "" }).collect::<Vec<_>>().join("\n"),
                None => self.content.to_string(),
            };
            if let Some((line, text)) = placement::ui_pixel(&self.abs, &shown, &self.root).filter(|(line, _)| !self.excluded_at("ui-pixel-literal", *line)) {
                return Some(format!(
                    "\nBLOCKED: pixel UI size in game code (line {line}: {text}).\n  Game UI sizes are fractions of the rg-ui frame; a game states intent and the framework scales it\n  (rapid-game/docs/UI_MANIFESTO.md). Use the rg-ui token or frame fraction, or add the mechanism to rg-ui.\n{}",
                    self.footer("ui-pixel-literal")
                ));
            }
        }
        if !self.excluded_file("doc-tree") && self.readable {
            if let Some(missing) = placement::missing_header(&self.abs, self.existed(), &call.cwd, &call.env) {
                return Some(format!("\nBLOCKED: {missing}\n{}", self.footer("doc-tree")));
            }
        }
        None
    }

    /// Documents rot by relative links with no target.
    fn check_links(&mut self) {
        if self.excluded_file("broken-doc-links") || !self.readable {
            return;
        }
        let dir = jspath::dirname(Style::native(), &self.abs);
        let mut bad: Vec<String> = Vec::new();
        for found in DOC_LINK.captures_iter(&self.content) {
            let Some(target) = found[1].split_whitespace().next() else { continue };
            if EXTERNAL_LINK.is_match(target) {
                continue;
            }
            let target = target.split('#').next().unwrap_or("");
            if target.is_empty() || bad.iter().any(|b| b == target) {
                continue;
            }
            if !local_files::exists(&jspath::resolve(Style::native(), &dir, &[target])) {
                bad.push(target.to_string());
            }
        }
        if !bad.is_empty() {
            self.said.push_str(&format!(
                "WARN broken doc links in {}: {}\n(Dead relative links rot the doc web — fix or correct the reference. Edit proceeds.)\n{}",
                self.file,
                bad.join("; "),
                self.footer("broken-doc-links")
            ));
        }
    }

    fn comment_findings(&self, source: &str) -> (Vec<Finding>, Vec<Finding>) {
        let env = &self.call.env;
        let alias = resolve_user(env, read_registry(&registry_path(env)).user.as_str());
        let scan = comments::Scan { source, ext: &self.ext, alias: &alias, whole_file: self.input.get("content").is_some_and(Value::is_string) };
        comments::findings(&scan, &|id, line| if line == 0 { self.excluded_file(id) } else { self.excluded_at(id, line) })
    }

    fn finish(&mut self, violations: Vec<Finding>, warnings: Vec<Finding>) -> Answer {
        let transcript = self.call.transcript();
        self.said.push_str(&warning_text(self.file, &warnings, &transcript));
        match blocked_text(self.file, &violations, &transcript) {
            Some(text) => self.refuse(text),
            None => self.pass(),
        }
    }

    /// The code with strings and comments blanked; the rendered text of JSX is copy, blanked with them.
    fn code_lines(&self) -> String {
        let jsx = listed(JSX, &self.ext);
        let view = |source: &str| Some(code_view::code_only(&if jsx { jsx_text::blank_jsx_text(source) } else { source.to_string() }));
        self.post().view_of(&self.content, view).unwrap_or_default()
    }

    /// What the comment checks read: string contents blanked, so comment-shaped string data is no comment.
    fn comment_source(&self) -> String {
        let post = self.post();
        if !listed(STRING_AWARE, &self.ext) || post.char_at.is_none() {
            return self.content.to_string();
        }
        post.view_of(&self.content, code_view::strings_blanked).unwrap_or_else(|| self.content.to_string())
    }

    fn check_code(&mut self) -> Answer {
        let (mut violations, mut warnings) = (Vec::new(), Vec::new());
        let scratch = self.git_root.is_empty() && is_temp_path(self.file, &self.call.env);
        let numbers = lines::judges_numbers(&self.norm, &self.ext) && !scratch && !self.excluded_file("magic-numbers");
        let code = numbers.then(|| self.code_lines());
        let checks = lines::Lines {
            lines: self.content.split('\n').collect(),
            skip_file: &|id| self.excluded_file(id),
            skip_line: &|id, line| self.excluded_at(id, line),
        };
        checks.check(code.as_deref(), &mut violations, &mut warnings);
        let (comment_violations, comment_warnings) = self.comment_findings(&self.comment_source());
        violations.extend(comment_violations);
        warnings.extend(comment_warnings);
        if !self.excluded_file("file-length") {
            self.check_length(&mut violations, &mut warnings);
        }
        if self.ext == "rhai" && !self.excluded_file("seed-choice") {
            let post = self.post();
            let written = seed_choice::Written {
                file: self.file,
                root: &self.root,
                kit_root: &self.call.kit_root,
                text: &post.text,
                fragment: &self.content,
                offset: post.offset,
            };
            let seeded = seed_choice::warning(&written, &|line| self.excluded_at("seed-choice", line));
            if !seeded.is_empty() {
                // Context, because standard error of an allowed call never reaches the agent.
                self.context = Some(seeded + &self.footer("seed-choice"));
            }
        }
        self.finish(violations, warnings)
    }

    /// Measured on the file after the write; an oversized file may still gain a few lines.
    fn check_length(&self, violations: &mut Vec<Finding>, warnings: &mut Vec<Finding>) {
        let before = match self.replay {
            Some(replay) => replay.get("baseLines").and_then(Value::as_i64).unwrap_or(0),
            None => self
                .readable
                .then(|| std::fs::read(&self.abs).ok())
                .flatten()
                .map_or(0, |bytes| String::from_utf8_lossy(&bytes).split('\n').count() as i64),
        };
        let after = self.post().text.split('\n').count() as i64;
        match file_length_verdict(before, after) {
            "block" if before > FILE_HARD => violations.push(Finding::new(
                "file-length",
                format!(
                    "File length {after} exceeds hard limit {FILE_HARD}: the file was already {before} lines before this edit, which adds {} net lines. An edit to a file already over the hard limit may add at most {OVERSIZED_NET_GROWTH_ALLOWED} net lines; an edit adding no more than that passes. Split the new code into its own module.",
                    after - before
                ),
            )),
            "block" => violations.push(Finding::new(
                "file-length",
                format!("File length {after} exceeds hard limit {FILE_HARD}: this edit pushes the file over the hard limit from {before} lines. Split it into cohesive modules."),
            )),
            "warn" => warnings.push(Finding::new("file-length", format!("File length {after} exceeds soft limit {FILE_SOFT} — consider splitting."))),
            _ => {}
        }
    }
}

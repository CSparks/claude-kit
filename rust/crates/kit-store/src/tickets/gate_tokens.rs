//! The one definition of every tag a gate accepts (hooks/lib/gate-tokens.mjs): a gate matches `regex()`, the printout
//! shows `form` and `meaning`. `MODEL_REFRESH`'s printed form and meaning depend on the date: see `printed`.

use std::sync::OnceLock;

use kit_base::clock::Clock;
use kit_base::ids::ID_CITE_SRC;
use kit_base::local_date::local_date;
use regex::Regex;

use super::js_text::JS_SPACE;
use super::model_refresh_paths::refresh_paths_tag;

pub struct Token {
    /// The key in the JavaScript `TOKENS` object.
    pub key: &'static str,
    pub name: &'static str,
    pub form: &'static str,
    pub meaning: &'static str,
    /// The pattern with `{S}` a space, `{N}` a non-space, `{W}` a word character and `{ID}` a work-item id.
    pattern: &'static str,
    compiled: OnceLock<Option<Regex>>,
}

impl Token {
    pub fn regex(&self) -> Option<&Regex> {
        self.compiled
            .get_or_init(|| {
                let source = self
                    .pattern
                    .replace("{S}", JS_SPACE)
                    .replace("{N}", &JS_SPACE.replacen('[', "[^", 1))
                    .replace("{W}", "[A-Za-z0-9_]")
                    .replace("{ID}", ID_CITE_SRC);
                Regex::new(&format!("(?i){source}")).ok()
            })
            .as_ref()
    }

    pub fn is_in(&self, text: &str) -> bool {
        self.regex().is_some_and(|pattern| pattern.is_match(text))
    }
}

macro_rules! tokens {
    ($($id:ident: $key:literal, $name:literal, $form:expr, $pattern:literal, $meaning:expr;)*) => {
        $(pub static $id: Token =
            Token { key: $key, name: $name, form: $form, meaning: $meaning, pattern: $pattern, compiled: OnceLock::new() };)*
        /// Every token in the JavaScript object's order.
        pub static TOKENS: &[&Token] = &[$(&$id),*];
    };
}

tokens! {
    JOB: "job", "job", "[job: fix]", r"\[job:{S}*((?:{W}|-)+){S}*\]",
        "the capability-table job this delegation serves (prompt or description; kit agents carry no default)";
    DIFFICULTY: "difficulty", "difficulty", "[difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m]", r"\[difficulty:{S}*[^\]]+\]",
        "the assessed difficulty of this job (KIT-T1414): each field 0-2, the sum names the tier and the tier the family (KIT-D169, KIT-D170)";
    MODEL_OVERRIDE: "modelOverride", "model-override", "[model-override: <reason>]", r"\[model-override:{S}*([^\]{S}][^\]]*)\]",
        "run a model outside the job row on purpose; the reason is logged on the roster row";
    ALLOW_FABLE: "allowFable", "allow-fable", "[allow-fable: <reason>]", r"\[allow-fable(?-u:\b)",
        "keep a deliberate model-less fable inherit";
    ESCALATE: "escalate", "escalate", "[escalate: <reason>]", r"\[escalate:{S}*([^\]{S}][^\]]*)\]",
        "a job dearer than the ticket type default (a failed first pass, spatial work, a regression)";
    READ_ONLY: "readOnly", "read-only", "[read-only: <reason>]", r"\[read-only:{S}*([^\]{S}][^\]]*)\]",
        "a writer-capable agent type that writes no repo file: research, or design/artifact work that writes only the scratchpad";
    TREE: "tree", "tree", "[tree: <absolute path>]", r"\[tree:{S}*([^\]]+)\]",
        "the git checkout root this agent writes in, when it is not the session checkout (a non-git path such as the scratchpad is ignored: use [read-only:])";
    PATHS: "paths", "paths", "[paths: a.rs, crates/b]", r"\[paths:{S}*([^\]]+)\]",
        "the repo-relative files or folders this writer will edit; required of a writer dispatched while another writer is in flight in the checkout, and of a patch worker";
    PATHS_UNKNOWN: "pathsUnknown", "paths: *", "[paths: *]", r"\[paths:{S}*\*{S}*\]",
        "the files are unknown; overlaps every other writer, so it passes only a checkout with no writer in flight";
    MAINTAINER_PARALLEL: "maintainerParallel", "maintainer-asked-parallel", "[maintainer-asked-parallel: <his words>]", r"\[maintainer-asked-parallel:{S}*[^\]{S}][^\]]*\]",
        "a writer whose [paths:] overlap an in-flight writer's, only on the maintainer's quoted words";
    MAINTAINER_TREE: "maintainerTree", "maintainer-asked-tree", "[maintainer-asked-tree: <his words>]", r"\[maintainer-asked-tree:{S}*[^\]{S}][^\]]*\]",
        "a [tree:] that is another registered project's checkout, when the brief cites no ticket of that project, only on the maintainer's quoted words";
    MAINTAINER_WORKTREE: "maintainerWorktree", "maintainer-asked-worktree", "[maintainer-asked-worktree: <his words>]", r"\[maintainer-asked-worktree:{S}*[^\]{S}][^\]]*\]",
        "a worktree dispatch, only on the maintainer's quoted words";
    MODEL_REFRESH: "modelRefresh", "model-refresh", "", r"\[model-refresh:{S}*([0-9]{4}-[0-9]{2}-[0-9]{2}){S}*\]",
        "";
    LESSONS_CHECKED: "lessonsChecked", "lessons-checked", "[lessons-checked: L-R01, L-S02]", r"\[lessons-checked:{S}*([^\]]*)\]",
        "rendering, performance, asset or streaming work cites the framework lessons it checked, or `[lessons-checked: none apply: <why>]`";
    RULINGS_CHECKED: "rulingsChecked", "rulings-checked", "[rulings-checked: <q inbox or q fts run, or inbox ids read>]", r"\[rulings-checked:{S}*[^\]{S}][^\]]*\]",
        "a design or plan brief cites the inbox search for maintainer rulings it made first, or `[rulings-checked: none apply: <why>]`";
    FRAMEWORK_CHECKED: "frameworkChecked", "framework-checked", "[framework-checked: <CRATES.md rows or crate surfaces read, per mechanism>]", r"\[framework-checked:{S}*([^\]{S}][^\]]*)\]",
        "in a repo that uses a framework with a crate index: a plan (in the plan text at plan-mode exit), a plan or design brief, or a build, fix, greenfield, targeted-change or refactor brief that mentions kerb, curb, edge, border, marking, stripe, path, road, junction, surface, ground or mesh names the indexed crates it read for each mechanism it proposes (a crate that exists in the index), or `[framework-checked: none apply: <why>]`";
    PRIOR_WORK_CHECKED: "priorWorkChecked", "prior-work-checked", "[prior-work-checked: <stashes, untracked files, patches, switched-off features read>]", r"\[prior-work-checked:{S}*[^\]{S}][^\]]*\]",
        "a build or fix brief in a checkout holding untracked source files or stashes under its [paths:] names what it read of them and how each is used, merged or reported (KIT-T1553)";
    OPTIONS_CHECKED: "optionsChecked", "options-checked", "[options-checked: none apply: <why>]", r"\[options-checked:{S}*none apply(?-u:\b)(?:{S}|[:\-])*{N}[^\]]*\]",
        "in the questionnaire text: the decisions and open tickets that match an option were read and none governs it";
    OPTIONS_CHECKED_IDS: "optionsCheckedIds", "options-checked (ids)", "[options-checked: RDG-D052, RDG-D137 govern this; no other recorded decision applies]", r"\[options-checked:[^\]]*(?-u:\b){ID}[^\]]*\]",
        "in the questionnaire text: names the decisions that govern the options (at least one id the store holds in force); the option-label matches are cleared, the tag text is never matched or required to be described, and a decision whose clause the question restates still blocks until the tag or the question names its id";
    WAIT_CHECKED: "waitChecked", "wait-checked", "[wait-checked: <the maintainer's recorded time budget, or why none applies>]", r"\[wait-checked:{S}*[^\]{S}][^\]]*\]",
        "in the question text: a recommended option or the summary that offers to accept a wait over 60 seconds names the maintainer's recorded time budget for it, or says why none applies (question-wait)";
    BUNDLE_CHECKED: "bundleChecked", "bundle-checked", "[bundle-checked: <why the label is one decision, or where each part is explained>]", r"\[bundle-checked:{S}*[^\]{S}][^\]]*\]",
        "in the question text: an option label such as \"Accept all four\" or \"All of the above\" is one decision on purpose, or its parts are explained elsewhere (question-bundle)";
    CONFORMANCE_NOT_AFFECTED: "conformanceNotAffected", "conformance", "[conformance: not affected: <why>]", r"\[conformance:{S}*not affected(?-u:\b)(?:{S}|[:\-])*{N}[^\]]*\]",
        "the work cannot move a framework default; otherwise the brief names the conformance test";
    UI_FRAMEWORK_CHECKED: "uiFrameworkChecked", "ui-framework-checked", "[ui-framework-checked: <rg-ui mechanism reused, or why none applies>]", r"\[ui-framework-checked:{S}*[^\]{S}][^\]]*\]",
        "UI sizing or layout work states the framework mechanism it reuses";
    NOT_PROCEDURAL: "notProcedural", "not-procedural", "[not-procedural: <why the asset is hand-made or one fixed mesh>]", r"\[not-procedural:{S}*[^\]{S}][^\]]*\]",
        "a brief that sends an asset for critique without naming 12 or more seeds says why the asset is not generated (seeds-for-critique, KIT-T1784)";
    TESTS: "tests", "tests", "[tests: troubleshoot <the fault>]", r"\[tests:{S}*(?:troubleshoot{S}+[^\]{S}][^\]]*|periodic batch{S}*)\]",
        "in a Cargo workspace a targeted test (one named test or test file) needs no tag; a brief that orders a whole suite says why: `[tests: troubleshoot <the fault>]`, or `[tests: periodic batch]` for the coordinator's own batch run; without a tag a brief orders no whole suite; what a change touched is tested before its commit (KIT-D195)";
    TESTS_SIGNOFF: "testsSignoff", "tests-signoff", "[tests-signoff: <his quoted words or the questionnaire answer>]", r"\[tests-signoff:{S}*[^\]{S}][^\]]*\]",
        "in a repo that uses rapid-game a brief that orders a whole suite carries the maintainer's sign-off, his words or the questionnaire answer naming what runs (RDG-D065); a targeted test (one named test or test file) needs no tag; `[tests: troubleshoot]` and `[tests: periodic batch]` do not pass there";
    TESTS_NONE: "testsNone", "tests: none", "[tests: none]", r"\[tests:{S}*none{S}*\]",
        "the brief touches nothing a test covers: it orders no test run and names `cargo check` as the verification";
    MAINTAINER_WORDS: "maintainerWords", "maintainer-words", "[maintainer-words: \"<his sentence>\"]", r"\[maintainer-words:{S}*[^\]{S}][^\]]*\]",
        "a feature or request brief quotes the maintainer";
    REUSES: "reuses", "reuses", "[reuses: <existing mechanism>]", r"\[reuses:{S}*[^\]{S}][^\]]*\]",
        "a variant of an existing feature names what it reuses, or `[reuses: none: <why>]`";
    HANDOFF_WAIVED: "handoffWaived", "handoff-waived", "[handoff-waived: <reason>]", r"\[handoff-waived:{S}*[^\]{S}][^\]]*\]",
        "replace an agent flagged for waste although it wrote no handoff (only when the handoff is impossible)";
    WRITE_HANDOFF: "writeHandoff", "write-handoff", "[write-handoff]", r"\[write-handoff\]",
        "the one message an agent retired for waste is resumed with: its handoff request";
    EMERGENCY: "emergency", "emergency", "[emergency: <why only he can answer it now>]", r"\[emergency:{S}*[^\]{S}][^\]]*\]",
        "in the question text, between quiet_hours (default 23:00 to 09:00): a question only the maintainer can answer, in an emergency, while quiet_hours_emergency is not false (quiet-hours)";
    RE_ASK: "reAsk", "re-ask", "[re-ask: <reason>]", r"\[re-ask:{S}*[^\]]+\]",
        "ask a question another session already asked and nobody resolved (in the question text)";
    CLEAN_ROOM: "cleanRoom", "clean-room", "[clean-room: rewriting from the manual, never the source]", r"(?:^|\n)[ \t]*(?:\[[^\]\n]*\][ \t]*)*\[clean-room:{S}*[^\]{S}<][^\]]*\]",
        "clean-room work, on a line of its own or after other tags: the agent's q code, sym, file and lines calls carry --clean-room, q fts and code-graph are refused, and no tool reads a file in the project's closed_paths";
}

/// Not in `TOKENS`, which holds what the JavaScript has: its gate text leaves this tag out.
pub static COMMIT_FOREIGN: Token = Token {
    key: "commitForeign",
    name: "commit-foreign",
    form: "[commit-foreign: <whose files>]",
    meaning: "in the commit message, not the prompt alone: a joint landing takes files that other writers changed",
    pattern: r"\[commit-foreign:{S}*[^\]{S}][^\]]*\]",
    compiled: OnceLock::new(),
};

/// The reassessment tag for a date.
pub fn model_refresh_form(date: &str) -> String {
    format!("[model-refresh: {date}]")
}

fn model_refresh_meaning() -> String {
    format!(
        "the weekly capability reassessment, on today's local date: a [job: research] brief that names research/models-capability-<the same date>.md (the tag date must equal the file's) and declares [paths:] whose every entry begins with research/ or .ai/decisions/ (with the slash: a bare .ai/decisions fails) or is .ai/config.yml or .ai/model-lineup.json, for example {}; it passes a stale capability table",
        refresh_paths_tag()
    )
}

/// `(form, meaning)` as `q gates` prints a token on `clock`'s local date.
pub fn printed(token: &Token, clock: Clock) -> (String, String) {
    if token.key == MODEL_REFRESH.key {
        return (model_refresh_form(&local_date(clock)), model_refresh_meaning());
    }
    (token.form.to_string(), token.meaning.to_string())
}

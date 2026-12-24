//! What a caller of the write scan supplies and gets back, and the context one segment is judged in.

use std::collections::BTreeSet;

use kit_base::Env;
use kit_store::turn_state::TurnStore;
use serde_json::{Map, Value};

use crate::inert::kit_led::KitCall;
use crate::inert::shell_variables::Values;
use crate::shell_segments::Segments;

/// A hit is what the caller's policy answered, a JSON value, so the scan can add its tags (`segment`, `from`, `token`,
/// `deletes`, `outsideTo`, `mtimeOnly`, ...) under the names the JavaScript uses. `Value::Null` is a policy that
/// answered nothing where an answer was owed.
pub type Hit = Value;

/// The hit with the tags set, as `{ ...hit, ...tags }` builds it: a hit that is no object yields the tags alone.
pub fn tagged(hit: Hit, tags: impl IntoIterator<Item = (&'static str, Value)>) -> Hit {
    let mut map = match hit {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    for (key, value) in tags {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

/// The directory the hit's path is relative to, kept when the hit already names one.
pub fn with_from(hit: Hit, from: impl FnOnce(&Hit) -> String) -> Hit {
    let named = hit.get("from").and_then(Value::as_str).is_some_and(|from| !from.is_empty());
    if named {
        return hit;
    }
    let from = from(&hit);
    tagged(hit, [("from", Value::String(from))])
}

/// The index of the segment a hit came from.
pub fn segment_of(hit: &Hit) -> Option<usize> {
    hit.get("segment").and_then(Value::as_u64).and_then(|i| usize::try_from(i).ok())
}

/// A span the scan cannot read, for the caller to build its own hit from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ambiguous {
    pub reason: String,
    pub at: usize,
    pub span: String,
    pub trigger: String,
}

/// How a gate judges what the scan finds.
pub trait ScanPolicy {
    /// One operand path of a writing command or redirect.
    fn hit(&self, path: &str) -> Option<Hit>;
    /// Inline code, a heredoc body or a scratch script that writes files.
    fn code_hit(&self, code: &str) -> Vec<Hit>;
    /// The text of a script the command runs; `None` leaves the reading to the scan (scripts under the temp folder).
    fn read_script(&self, _path: &str) -> Option<String> {
        None
    }
    /// Whether the gate builds its own hit for text the scan cannot read; true exactly when [`ScanPolicy::ambiguous`]
    /// answers `Some`.
    fn judges_ambiguity(&self) -> bool {
        false
    }
    /// That hit (`Some(Value::Null)` for a gate that lets the text pass); `None` for a gate that builds none.
    fn ambiguous(&self, _unread: &Ambiguous) -> Option<Hit> {
        None
    }
}

/// A git call that may take files it does not name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sweep<'a> {
    pub verb: &'a str,
    pub path: &'a str,
    pub what: &'a str,
    pub always: bool,
}

/// A gate that judges what a call removes.
pub trait Removals {
    /// A delete operand a variable or substitution supplies.
    fn unresolved(&self, operand: &str) -> Hit;
    fn sweep(&self, sweep: &Sweep) -> Hit;
}

/// The values a substitution body inherits from the segment that runs it.
#[derive(Clone, Debug, Default)]
pub struct Outer {
    pub vars: Values,
    pub leaders: Values,
}

/// A segment of this command, or of a command that runs it.
#[derive(Clone, Debug)]
pub struct Ancestor {
    pub text: String,
    pub vars: Values,
    pub cwd: String,
    /// One of the `cd` segments that open its command.
    pub moves: bool,
}

#[derive(Clone)]
pub struct ScanOptions<'a> {
    pub policy: &'a dyn ScanPolicy,
    pub env: &'a Env,
    /// The kit copy the running hooks come from, and the turn state its verbs are recorded in.
    pub kit_root: &'a str,
    pub turns: &'a TurnStore,
    /// `bash`, `powershell`, or empty.
    pub shell: String,
    /// The directory the command starts in, absolute.
    pub cwd: String,
    pub judge_move_sources: bool,
    pub exempt_by_destination: bool,
    pub removals: Option<&'a dyn Removals>,
    pub outer: Option<Outer>,
    /// The command is what is left of one that feeds code to an interpreter.
    pub code_fed: bool,
    pub script_depth: usize,
    pub ancestors: Vec<Ancestor>,
}

impl<'a> ScanOptions<'a> {
    pub fn new(policy: &'a dyn ScanPolicy, call: &KitCall<'a>, shell: &str) -> Self {
        let KitCall { cwd, kit_root, env, turns } = *call;
        ScanOptions {
            policy,
            env,
            kit_root,
            turns,
            shell: shell.to_string(),
            cwd: cwd.to_string(),
            judge_move_sources: false,
            exempt_by_destination: false,
            removals: None,
            outer: None,
            code_fed: false,
            script_depth: 0,
            ancestors: Vec::new(),
        }
    }
}

/// What one segment is judged with. `options.cwd` is the directory the segment runs in.
#[derive(Clone)]
pub struct ScanContext<'a> {
    pub options: ScanOptions<'a>,
    /// The directory the whole command starts in.
    pub start_dir: String,
    pub parts: &'a Segments,
    /// The command as the caller gave it.
    pub raw: &'a str,
    /// The segment's index in `parts`.
    pub at: usize,
    pub vars: Values,
    pub leaders: Values,
    /// The functions defined earlier whose arguments are data.
    pub functions: BTreeSet<String>,
    pub touch_place_known: bool,
    /// How many git calls run this segment.
    pub depth: usize,
}

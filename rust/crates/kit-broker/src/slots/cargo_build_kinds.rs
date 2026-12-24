//! Which target kinds a cargo command line compiles (scripts/broker/cargo-build-kinds.mjs).

pub const ALL_KINDS: [&str; 5] = ["lib", "bin", "test", "bench", "example"];
pub const SOURCE_KINDS: [&str; 2] = ["lib", "bin"];

const ALL_TARGETS_FLAG: &str = "--all-targets";
const SOURCE_ONLY: [&str; 13] = ["build", "b", "check", "c", "clippy", "doc", "d", "rustc", "rustdoc", "run", "r", "install", "fix"];
const TEST_COMMANDS: [&str; 2] = ["test", "t"];
/// Words the JavaScript's flag table also answers for, through `Object.prototype`: each counts as a named flag that adds
/// no kind.
const PROTOTYPE_NAMES: [&str; 12] = [
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kinds(Vec<&'static str>);

impl Kinds {
    pub fn all() -> Kinds {
        Kinds(ALL_KINDS.to_vec())
    }

    fn of(kinds: &[&'static str]) -> Kinds {
        let mut out: Vec<&'static str> = Vec::new();
        for kind in kinds {
            if !out.contains(kind) {
                out.push(kind);
            }
        }
        Kinds(out)
    }

    pub fn has(&self, kind: &str) -> bool {
        self.0.contains(&kind)
    }

    pub fn names(&self) -> &[&'static str] {
        &self.0
    }
}

fn flag_kind(flag: &str) -> Option<&'static str> {
    match flag {
        "--lib" | "--doc" => Some("lib"),
        "--bin" | "--bins" => Some("bin"),
        "--test" | "--tests" => Some("test"),
        "--bench" | "--benches" => Some("bench"),
        "--example" | "--examples" => Some("example"),
        _ => None,
    }
}

fn subcommand_of(args: &[String]) -> &str {
    args.iter().find(|a| !a.starts_with('-') && !a.starts_with('+')).map_or("", String::as_str)
}

/// The kinds the command compiles for a selected package.
pub fn built_kinds(args: &[String]) -> Kinds {
    let list: Vec<&str> = args.iter().take_while(|a| *a != "--").map(|a| a.split('=').next().unwrap_or("")).collect();
    if list.contains(&ALL_TARGETS_FLAG) {
        return Kinds::all();
    }
    let named: Vec<&str> = list.iter().copied().filter(|a| flag_kind(a).is_some() || PROTOTYPE_NAMES.contains(a)).collect();
    if !named.is_empty() {
        let mut kinds = SOURCE_KINDS.to_vec();
        kinds.extend(named.iter().filter_map(|a| flag_kind(a)));
        return Kinds::of(&kinds);
    }
    let sub = subcommand_of(args);
    if SOURCE_ONLY.contains(&sub) {
        return Kinds::of(&SOURCE_KINDS);
    }
    if TEST_COMMANDS.contains(&sub) {
        return Kinds::of(&["lib", "bin", "test", "example"]);
    }
    Kinds::all()
}

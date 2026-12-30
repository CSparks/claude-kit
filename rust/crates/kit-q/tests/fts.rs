//! `q fts` through this program and through the JavaScript, each with a database of its own: the same output, error text and
//! exit code.
//!
//! `real_lines_are_answered_the_same` asks what real sessions asked: `KIT_PARITY_LINES` is a file with one JSON list of words
//! a line, `q` first (see `examples/said_lines.rs` of kit-api), `KIT_PARITY_CWD` the project folder to ask from,
//! `KIT_PARITY_SKIP` and `KIT_PARITY_TAKE` a part of the lines. It only reads the stores of this machine.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../scripts/q.mjs");
const REGISTRY: &str = "CLAUDE_KIT_REGISTRY";

struct Machine(PathBuf);

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn item(head: &str, body: &str) -> String {
    format!("---\n{head}\n---\n\n{body}\n")
}

impl Machine {
    fn empty(name: &str) -> Machine {
        let home = std::env::temp_dir().join(format!("kit-q-fts-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        Machine(home)
    }

    /// The project `road` with an item of each kind, its repo indexed, and a second project.
    fn with_projects(name: &str) -> Machine {
        let machine = Machine::empty(name);
        let road = machine.0.join("road");
        write(&road.join(".ai/config.yml"), "ids:\n  key: RD\n  pad: 3\n");
        write(&road.join(".ai/tickets/RD-T001-width.md"), &item("id: RD-T001\ntitle: Road-width of a bend\ntype: bug\nstatus: todo\npriority: high", "The bend is too narrow for a lorry."));
        write(&road.join(".ai/decisions/RD-D001-bend.md"), &item("id: RD-D001\ntitle: Bends\nstatus: decided", "**Rejected:** a narrow bend.\n\n**Decision:** Every bend\n  widens.\n\nMore."));
        write(&road.join(".ai/notes/RD-N001.md"), &item("id: RD-N001\ntitle: Kerbs", "Kerbs are grey."));
        write(&road.join("docs/bend.md"), "# Notes\nA lorry needs a wide bend, twelve metres.\n");
        write(&road.join("src/bend.rs"), "pub fn bend_width() {}\npub struct LorryTurn;\nfn other() {}\n");
        let git = |args: &[&str]| assert!(Command::new("git").args(args).current_dir(&road).status().unwrap().success());
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "t"]);
        write(&machine.0.join("sea/.ai/config.yml"), "ids:\n  key: SEA\n");
        write(&machine.0.join("sea/.ai/tickets/SEA-T001.md"), &item("id: SEA-T001\ntitle: Harbour bend\ntype: feature\nstatus: done", "A narrow channel."));
        let projects = serde_json::json!({ "projects": { "road": road, "sea": machine.0.join("sea") } });
        write(&machine.0.join("registry.json"), &projects.to_string());
        machine
    }

    fn run(&self, side: &str, mut command: Command, words: &[String], cwd: &Path) -> Output {
        command.args(words).current_dir(cwd).env("CLAUDE_KIT_DB", self.0.join(side).join("items.db")).env("CLAUDE_KIT_BUG_STORE", &self.0);
        for name in ["CLAUDE_CODE_SESSION_ID", "CLAUDE_KIT_UNBOUNDED_AI"] {
            command.env_remove(name);
        }
        let registry = self.0.join("registry.json");
        if registry.exists() {
            command.env(REGISTRY, registry).env("CLAUDE_KIT_CODE_INDEX_DIR", self.0.join(side).join("index"));
        }
        command.output().unwrap()
    }

    fn rust(&self, words: &[String], cwd: &Path) -> Output {
        self.run("rust", Command::new(env!("CARGO_BIN_EXE_kit-q")), words, cwd)
    }

    /// What differs between the two programs, `None` when nothing does.
    fn difference(&self, words: &[String], cwd: &Path) -> Option<String> {
        let mut node = Command::new("node");
        node.arg(SCRIPT);
        let (old, new) = (self.run("node", node, words, cwd), self.rust(words, cwd));
        let told = |out: &Output| (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned(), out.status.code());
        (told(&old) != told(&new)).then(|| format!("{words:?}\n  node {:?}\n  rust {:?}", told(&old), told(&new)))
    }
}

fn words(line: &str) -> Vec<String> {
    std::iter::once("fts").chain(line.split(' ')).map(str::to_string).collect()
}

#[test]
fn every_form_is_answered_as_the_javascript_answers_it() {
    let machine = Machine::with_projects("forms");
    let road = machine.0.join("road");
    let lines = [
        "narrow", "road-width", "bend lorry", "bend zebra", "zebra", "wid*", "narrow OR grey", "narrow AND", "--any zebra bend", "--limit 1 bend",
        "--limit 0 bend", "--limit x bend", "--scope all bend", "--scope sea bend", "--project sea bend", "--project none bend", "--scope a --project sea bend",
        "--path src bend", "--json bend", "--json zebra", "kerbs", "-", "LorryTurn", "bend_width other",
    ];
    let found: Vec<String> = lines.iter().filter_map(|line| machine.difference(&words(line), &road)).collect();
    assert!(found.is_empty(), "{} differ:\n{}", found.len(), found.join("\n"));
    assert_eq!(machine.difference(&words("bend"), &road.join("src")), None, "from a folder of the project");
    assert_eq!(machine.difference(&words("bend"), &machine.0), None, "from no project");
}

#[test]
fn an_item_written_a_moment_ago_is_found_and_one_deleted_is_not() {
    let machine = Machine::with_projects("fresh");
    let road = machine.0.join("road");
    let holds = |text: &str| String::from_utf8_lossy(&machine.rust(&words(text), &road).stdout).contains("RD-T002");
    let file = road.join(".ai/tickets/RD-T002-kerb.md");
    assert!(!holds("tarmac"));
    write(&file, &item("id: RD-T002\ntitle: Tarmac\ntype: bug\nstatus: todo", "Black."));
    assert!(holds("tarmac"));
    fs::remove_file(&file).unwrap();
    assert!(!holds("tarmac"));
}

#[test]
#[ignore = "asks the stores of this machine; name KIT_PARITY_LINES and KIT_PARITY_CWD"]
fn real_lines_are_answered_the_same() {
    let named = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let (lines, cwd) = (fs::read_to_string(named("KIT_PARITY_LINES")).unwrap(), PathBuf::from(named("KIT_PARITY_CWD")));
    let machine = Machine::empty("real");
    let lines: Vec<Vec<String>> = lines.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let count = |name: &str, other: usize| std::env::var(name).map_or(other, |text| text.parse().expect("a count"));
    let of_verb = lines.iter().filter(|line| line.get(1).is_some_and(|verb| verb == "fts"));
    let asked: Vec<&Vec<String>> = of_verb.skip(count("KIT_PARITY_SKIP", 0)).take(count("KIT_PARITY_TAKE", usize::MAX)).collect();
    let found: Vec<String> = asked.iter().filter_map(|line| machine.difference(&line[1..], &cwd)).collect();
    println!("{} lines asked, {} differ", asked.len(), found.len());
    assert!(!asked.is_empty() && found.is_empty(), "{}", found.join("\n"));
}

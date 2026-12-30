//! `q fts` through this program and through the JavaScript, each with a database of its own: the same output, error text and
//! exit code.
//!
//! `real_lines_are_answered_the_same` asks what real sessions asked: `KIT_PARITY_LINES` is a file with one JSON list of words
//! a line, `q` first (see `examples/said_lines.rs` of kit-api), `KIT_PARITY_CWD` the project folder to ask from,
//! `KIT_PARITY_SKIP` and `KIT_PARITY_TAKE` a part of the lines. It only reads the stores of this machine.

mod machine;

use std::fs;
use std::path::{Path, PathBuf};

use machine::{difference, item, write, Machine};

fn differs(machine: &Machine, words: &[String], cwd: &Path) -> Option<String> {
    difference(words, &machine.node(words, cwd), &machine.rust(words, cwd))
}

fn words(line: &str) -> Vec<String> {
    std::iter::once("fts").chain(line.split(' ')).map(str::to_string).collect()
}

#[test]
fn every_form_is_answered_as_the_javascript_answers_it() {
    let machine = Machine::with_projects("fts-forms");
    let road = machine.0.join("road");
    let lines = [
        "narrow", "road-width", "bend lorry", "bend zebra", "zebra", "wid*", "narrow OR grey", "narrow AND", "--any zebra bend", "--limit 1 bend",
        "--limit 0 bend", "--limit x bend", "--scope all bend", "--scope sea bend", "--project sea bend", "--project none bend", "--scope a --project sea bend",
        "--path src bend", "--json bend", "--json zebra", "kerbs", "-", "LorryTurn", "bend_width other",
    ];
    let found: Vec<String> = lines.iter().filter_map(|line| differs(&machine, &words(line), &road)).collect();
    assert!(found.is_empty(), "{} differ:\n{}", found.len(), found.join("\n"));
    assert_eq!(differs(&machine, &words("bend"), &road.join("src")), None, "from a folder of the project");
    assert_eq!(differs(&machine, &words("bend"), &machine.0), None, "from no project");
}

#[test]
fn an_item_written_a_moment_ago_is_found_and_one_deleted_is_not() {
    let machine = Machine::with_projects("fts-fresh");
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
    let machine = Machine::empty("fts-real");
    let lines: Vec<Vec<String>> = lines.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let count = |name: &str, other: usize| std::env::var(name).map_or(other, |text| text.parse().expect("a count"));
    let of_verb = lines.iter().filter(|line| line.get(1).is_some_and(|verb| verb == "fts"));
    let asked: Vec<&Vec<String>> = of_verb.skip(count("KIT_PARITY_SKIP", 0)).take(count("KIT_PARITY_TAKE", usize::MAX)).collect();
    let found: Vec<String> = asked.iter().filter_map(|line| differs(&machine, &line[1..], &cwd)).collect();
    println!("{} lines asked, {} differ", asked.len(), found.len());
    assert!(!asked.is_empty() && found.is_empty(), "{}", found.join("\n"));
}

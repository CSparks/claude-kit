//! The register of the kit itself: it lost no rule of the block and the contract it came from, everything made from it is
//! up to date, tier 1 keeps its size, and a rule comes in only where there is room and nothing says it already.

use std::collections::BTreeSet;
use std::process::Command;

use kit_base::Env;
use kit_store::rules::add::{add, repeated, with_rule};
use kit_store::rules::render::{agent_lines, at_start, contract_text, in_contract, main_lines, stale_files, start_lines, tier_1_chars, TIER_1_CHARS};
use kit_store::rules::{read_topics, Act, Kind, Project, Reader, Register, Rule, Topic, REGISTER};
use kit_store::tickets::model_tag::Definitions;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
/// The lines of the standing-rules block as it was before the register.
const BLOCK: &str = include_str!("rules/block-before.txt");
/// The commit and the file of the whole contract as it was before the register.
const CONTRACT: &str = "0e55ab26:docs/rules/contract.md";
/// Rules said another way since, by what each says instead: the block is no longer where a rule is put.
const SAID_ANOTHER_WAY: [(&str, &str); 7] = [
    ("Search with `q`, never local grep", "Search with `q` (`q code <text>`"),
    ("Record a rule or decision he states that turn (`t decide --file`, verbatim).", "Record a rule or decision he states that turn: `t decide --file`, his words verbatim;"),
    ("Every process rule he dictates goes into the kit the same turn (block and contract)", "Every process rule he dictates goes into the kit the same turn (`q rules kit`)"),
    ("- **Every process rule he dictates goes into the kit the same turn** (the standing-rules block", "- **Every process rule he dictates goes into the kit the same turn** (the rule register)"),
    ("- **Decisions / directives** go in DECISIONS the turn they happen.", "- **Decisions / directives** go in DECISIONS the turn they happen."),
    ("- **Five more rules he stated (KIT-D174 to KIT-D178), each a line in the block:**", "One of five rules he stated (KIT-D174 to KIT-D178):"),
    ("When a gate blocks because a protocol was not followed, the session that hit it writes that protocol into this file", "the session that hit it writes that protocol into its topic here"),
];
/// What the contract said of its own file and its own sections, which no rule needs.
const ABOUT_THE_FILE: [&str; 2] = ["Loaded by situation, not at startup:", "Universal rules for every repo."];

fn register() -> Register {
    Register::read(KIT).expect("the register")
}

fn topics(register: &Register) -> Vec<Topic> {
    read_topics(KIT, register).expect("the topics")
}

fn squeezed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every line and every full text, each squeezed to one space between words.
fn everything(register: &Register) -> String {
    let lines = register.rules.iter().map(|rule| rule.line.clone());
    let full = topics(register).into_iter().flat_map(|topic| topic.sections).map(|(_, text)| text);
    lines.chain(full).map(|text| squeezed(&text)).collect::<Vec<_>>().join("\n")
}

/// The list items, numbered items and paragraphs of a document, without its headings.
fn statements(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut goes_on = false;
    for line in text.lines() {
        let is_item = line.starts_with("- ") || line.split_once(". ").is_some_and(|(number, _)| number.parse::<u8>().is_ok());
        if line.trim().is_empty() || line.starts_with('#') {
            goes_on = false;
        } else if goes_on && !is_item {
            let last = found.last_mut().expect("a statement goes on");
            *last = format!("{last} {}", line.trim());
        } else {
            found.push(line.trim().to_string());
            goes_on = true;
        }
    }
    found
}

fn old_contract() -> String {
    let out = Command::new("git").args(["-C", KIT, "show", CONTRACT]).output().expect("git starts");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The statements neither there word for word nor known to be said another way.
fn missing(statements: impl IntoIterator<Item = String>, everything: &str) -> Vec<String> {
    // A paragraph of several rules stands apart now, each sentence still whole.
    let is_each_sentence_said = |statement: &str| squeezed(statement).split(". ").all(|sentence| everything.contains(sentence));
    let is_said = |statement: &String| {
        is_each_sentence_said(statement)
            || SAID_ANOTHER_WAY.iter().any(|(old, new)| statement.starts_with(old) && everything.contains(new))
            || ABOUT_THE_FILE.iter().any(|start| statement.starts_with(start))
    };
    statements.into_iter().filter(|statement| !is_said(statement)).collect()
}

#[test]
fn no_rule_of_the_old_block_is_missing() {
    let lost = missing(BLOCK.lines().map(str::to_string), &everything(&register()));
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn no_rule_of_the_old_contract_is_missing() {
    let old = statements(&old_contract());
    assert!(old.len() > 100, "{} statements", old.len());
    let lost = missing(old, &everything(&register()));
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn a_rule_taken_out_is_missed() {
    let all = everything(&register());
    let line = "Judge every game picture as a hostile critic against photographs; name each fault; never call it right with one.";
    assert_eq!(missing([line.to_string()], &all.replace(line, "")), [line]);
}

#[test]
fn every_full_text_is_of_a_rule_of_its_topic() {
    let register = register();
    for topic in topics(&register) {
        for (id, text) in &topic.sections {
            assert!(!text.is_empty() && register.rules.iter().any(|rule| rule.id == *id && rule.topic == topic.name), "{}: {id}", topic.name);
        }
    }
}

#[test]
fn what_is_made_from_the_register_is_up_to_date() {
    let stale: Vec<String> = stale_files(KIT, &register()).unwrap().into_iter().map(|(file, _)| file).collect();
    assert!(stale.is_empty(), "run `t rule --sync` in the kit: {stale:?}");
}

#[test]
fn tier_1_keeps_its_size_and_reaches_every_reader_it_names() {
    let register = register();
    let topics = topics(&register);
    let chars = tier_1_chars(&register, &topics);
    assert!(chars <= TIER_1_CHARS, "{chars} of {TIER_1_CHARS}");
    let contract = contract_text(&register, &topics);
    for rule in register.rules.iter().filter(|rule| rule.tier == 1) {
        for &reader in &rule.readers {
            let text = if in_contract(rule) { contract.clone() } else if reader == Reader::Main { main_lines(&register).join("\n") } else { agent_lines(&register, reader).join("\n") };
            assert!(text.contains(&rule.line), "{} for {}", rule.id, reader.name());
        }
    }
    for topic in &topics {
        assert!(contract.contains(&format!("`{}`", topic.name)), "{} is named before its work", topic.name);
    }
}

#[test]
fn tier_1_holds_nothing_of_one_kind_of_project() {
    assert!(register().rules.iter().filter(|rule| rule.tier == 1).all(|rule| rule.project == Kind::Any));
}

#[test]
fn an_agent_starts_with_the_rules_of_its_kind_alone() {
    let register = register();
    let (writer, reader) = (agent_lines(&register, Reader::Writer).join("\n"), agent_lines(&register, Reader::ReadOnly).join("\n"));
    assert!(writer.contains("crates it edited compiling") && !reader.contains("crates it edited compiling"), "{reader}");
    assert!(reader.contains("sets no word limit") && !writer.contains("sets no word limit"), "{writer}");
    for text in [&writer, &reader] {
        assert!(!text.contains("AskUserQuestion") && !text.contains("photographs") && text.contains("q rules <topic>"), "{text}");
    }
}

#[test]
fn an_agent_that_runs_nothing_carries_no_rule_of_running() {
    let read = |name: &str| std::fs::read_to_string(format!("{KIT}/agents/{name}.md")).unwrap();
    for name in ["analyst", "analyst-max"] {
        assert!(read(name).contains("\nruns: nothing\n") && !read(name).contains("## Waiting on builds") && read(name).contains("## Search"), "{name}");
    }
    let rule = std::fs::read_to_string(format!("{KIT}/docs/wait-rule.md")).unwrap();
    assert!(read("implementer").contains(rule.trim_end()) && read("perf-tuner").contains(rule.trim_end()));
}

/// An edit waits by itself (KIT-D240), so the one mention is the rule against it.
#[test]
fn no_definition_command_or_brief_sends_an_agent_to_wait_for_a_build() {
    let folder = |name: &str| std::fs::read_dir(format!("{KIT}/{name}")).unwrap().flatten().map(|entry| entry.path()).collect::<Vec<_>>();
    let files = [folder("agents"), folder("commands"), vec![format!("{KIT}/docs/wait-rule.md").into(), format!("{KIT}/docs/delegation.md").into()]].concat();
    assert!(files.len() > 20);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.matches("builds --wait").count(), text.matches("just send it, no `builds --wait`").count(), "{}", file.display());
    }
}

#[test]
fn an_agent_whose_definition_carries_its_rules_is_handed_none() {
    let register = register();
    let env = Env::default();
    let handed = |kind: &str| start_lines(&register, &Definitions { env: &env, kit_root: KIT }, "", kind).join("\n");
    assert_eq!((handed("claude-kit:implementer"), handed("analyst")), (String::new(), String::new()));
    assert!(handed("general-purpose").contains("writer agent") && !handed("general-purpose").contains("Search with `q`"));
    assert!(handed("Explore").contains("read-only agent") && handed("Explore").contains("Search with `q`"), "it has no contract");
}

#[test]
fn a_kind_of_project_is_read_from_its_files() {
    let game = Project { is_game: true, uses_rapid_game: false };
    assert!(game.holds(Kind::Game) && game.holds(Kind::Any) && !game.holds(Kind::RapidGame));
    assert_eq!(Project::of(KIT, KIT), Project::default());
}

fn new_rule(tier: u8, line: &str) -> Rule {
    let acts = if tier == 2 { vec![Act::Commit] } else { Vec::new() };
    Rule { id: "zebra-crossing".into(), tier, topic: "git".into(), project: Kind::Any, acts, readers: Reader::ALL.to_vec(), gate: "-".into(), source: "KIT-D255".into(), line: line.into() }
}

#[test]
fn a_new_rule_is_refused_when_it_repeats_one_or_does_not_fit() {
    let register = register();
    let refused = |rule: &Rule, apart: &[String]| with_rule(KIT, &register, rule, apart).expect_err("refused");
    let again = new_rule(3, "Stay on main: make no clones, branches or worktrees.");
    assert!(refused(&again, &[]).contains("it repeats 'stay-on-main'"));
    assert!(with_rule(KIT, &register, &again, &["stay-on-main".into()]).is_ok(), "another rule by his word");
    let other = "Zebras cross quietly under purple lanterns whenever seventeen violins finish tuning; ".repeat(2);
    let whole = with_rule(KIT, &register, &new_rule(3, other.trim()), &[]).unwrap();
    let at = whole.rules.iter().position(|rule| rule.id == "zebra-crossing").unwrap();
    assert_eq!((whole.rules[at - 1].topic.as_str(), whole.rules.len()), ("git", register.rules.len() + 1));
    let room = TIER_1_CHARS - tier_1_chars(&register, &topics(&register));
    if room < other.len() {
        let said = refused(&new_rule(1, other.trim()), &[]);
        assert!(said.contains("move one of these down first") && said.contains("search-q"), "{said}");
    }
    assert!(refused(&new_rule(3, &"a ".repeat(300)), &[]).contains("at most 200 characters"));
    assert!(refused(&Rule { topic: "zoo".into(), ..new_rule(3, other.trim()) }, &[]).contains("no topic 'zoo'"));
}

#[test]
fn no_two_rules_of_the_register_repeat_each_other() {
    // Filing every fault and fixing the cause of a block are two rules in much the same words.
    const TWO_RULES: [&str; 2] = ["fix-every-fault", "fix-the-cause"];
    let register = register();
    let apart = |rule: &Rule| if TWO_RULES.contains(&rule.id.as_str()) { TWO_RULES.map(str::to_string).to_vec() } else { vec![rule.id.clone()] };
    let twins: BTreeSet<String> =
        register.rules.iter().filter_map(|rule| repeated(&register, &rule.line, &apart(rule)).map(|same| format!("{} says {}", rule.id, same.id))).collect();
    assert!(twins.is_empty(), "{twins:#?}");
}

#[test]
fn a_rule_that_comes_in_reaches_every_file_made_from_the_register() {
    let dir = std::env::temp_dir().join(format!("kit-rules-{}", std::process::id()));
    let put = |below: &str, text: &str| {
        let file = dir.join(below);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    let register = register();
    put(REGISTER, &register.text());
    for topic in topics(&register) {
        put(&format!("docs/rules/topics/{}.md", topic.name), &format!("# {}\nbefore: {}\n", topic.title, topic.before));
    }
    put("user-config/CLAUDE.global.md", "");
    put("docs/wait-rule.md", "## Waiting on builds and tests\n");
    put("agents/one.md", "---\nname: one\ntools: Read, Edit\n---\n\n=== STANDING RULES (old) ===\n- old\n\nYou are one.\n");
    let kit = dir.to_string_lossy().into_owned();
    let line = "Zebras cross quietly under purple lanterns.";
    let written = add(&kit, &new_rule(2, line), Some("Always at dusk."), &[]).unwrap();
    assert!(written.contains(&REGISTER.to_string()) && written.contains(&"agents/one.md".to_string()), "{written:?}");
    let read = |below: &str| std::fs::read_to_string(dir.join(below)).unwrap();
    assert!(read("agents/one.md").contains(line) && read("agents/one.md").contains("You are one.") && !read("agents/one.md").contains("- old"));
    assert!(read("docs/rules/topics/git.md").ends_with("## zebra-crossing\nAlways at dusk.\n"));
    assert!(stale_files(&kit, &Register::read(&kit).unwrap()).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A rule of tier 2 stands at the start of a reader or is one a notice shows it.
#[test]
fn every_rule_of_tier_2_has_an_act_its_readers_reach() {
    for rule in register().rules.iter().filter(|rule| rule.tier == 2) {
        for &reader in &rule.readers {
            let is_reached = match reader {
                Reader::Main => !rule.acts.iter().all(|act| *act == Act::Finish),
                _ => at_start(rule, reader) || rule.acts.iter().any(|act| ![Act::Question, Act::Report, Act::Night, Act::Analysis, Act::Finish].contains(act)),
            };
            assert!(is_reached, "{} never reaches {}", rule.id, reader.name());
        }
    }
}

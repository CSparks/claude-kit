//! What is made from the register: the startup contract, the rules message of the main session, and the rules of each kind
//! of agent, which stand in its definition.

use std::fs;

use kit_base::Env;

use super::{at, read_topics, reader_of, Act, Kind, Reader, Register, Rule, Topic};
use crate::agent_gate_guide::{replacement_table_text, REPLACEMENT_TITLE};
use crate::tickets::model_tag::Definitions;

pub const CONTRACT: &str = "user-config/CLAUDE.global.md";
/// The rules message as the JavaScript of `hooks/legacy` prints it.
pub const MAIN_TEXT: &str = "docs/rules/main-session.txt";
const AGENTS: &str = "agents";
const WAIT_RULE: &str = "docs/wait-rule.md";
const WAIT_HEAD: &str = "\n## Waiting on builds and tests";
/// A line of a definition's frontmatter: its agent starts no build, test or program.
const RUNS_NOTHING: &str = "\nruns: nothing\n";
/// The most characters of tier 1: the contract and the rules message together.
pub const TIER_1_CHARS: usize = 6000;

/// How a list of rules opens wherever it stands.
pub const TITLE_HEAD: &str = "=== STANDING RULES (";
const LOOK_UP: &str = "- Before other work its rules: `q rules` lists the topics, `q rules <topic>` prints one in full.";
/// The topic the contract opens with.
const KIT_TOPIC: &str = "kit";
/// Agent types the harness starts without the contract.
const WITHOUT_CONTRACT: [&str; 2] = ["explore", "plan"];

/// Acts every agent of a kind is there for, so their rules stand at its start and are not shown again.
fn own_acts(reader: Reader) -> &'static [Act] {
    match reader {
        Reader::Main => &[],
        Reader::Writer => &[Act::Edit, Act::Build, Act::Commit, Act::Finish],
        Reader::ReadOnly => &[Act::Analysis],
    }
}

/// True for a rule of the contract, which the session and its agents read alike.
pub fn in_contract(rule: &Rule) -> bool {
    rule.tier == 1 && rule.is_for(Reader::Main) && rule.readers.len() > 1
}

/// True for a rule of the text a reader starts with besides the contract.
pub fn at_start(rule: &Rule, reader: Reader) -> bool {
    rule.is_for(reader) && rule.project == Kind::Any && !in_contract(rule) && (rule.tier == 1 || rule.is_shown_by(own_acts(reader)))
}

fn bullets<'a>(rules: impl Iterator<Item = &'a Rule>) -> Vec<String> {
    rules.map(|rule| format!("- {}", rule.line)).collect()
}

/// The rules message of the main session.
pub fn main_lines(register: &Register) -> Vec<String> {
    let rules = register.rules.iter().filter(|rule| at_start(rule, Reader::Main));
    std::iter::once(format!("{TITLE_HEAD}main session, every turn) ===")).chain(bullets(rules)).collect()
}

/// The rules of a kind of agent, as its definition carries them.
pub fn agent_lines(register: &Register, reader: Reader) -> Vec<String> {
    let rules = register.rules.iter().filter(|rule| at_start(rule, reader));
    let title = format!("{TITLE_HEAD}{} agent) ===", reader.name());
    std::iter::once(title).chain(bullets(rules)).chain([LOOK_UP.to_string()]).collect()
}

/// What an agent is handed at its start, empty when its definition carries it.
pub fn start_lines(register: &Register, definitions: &Definitions, root: &str, agent_type: &str) -> Vec<String> {
    let name = agent_type.rsplit(':').next().unwrap_or_default();
    if carries_rules(definitions.kit_root, name) {
        return Vec::new();
    }
    let reader = reader_of(definitions, root, agent_type);
    let mut lines = agent_lines(register, reader);
    if WITHOUT_CONTRACT.contains(&name.to_lowercase().as_str()) {
        let shared = register.rules.iter().filter(|rule| in_contract(rule) && rule.is_for(reader));
        lines.splice(1..1, bullets(shared));
    }
    lines
}

/// True for an agent the kit defines: its definition opens with its rules.
fn carries_rules(kit_root: &str, name: &str) -> bool {
    !name.is_empty() && fs::read_to_string(at(kit_root, &format!("{AGENTS}/{name}.md"))).is_ok_and(|text| text.contains(TITLE_HEAD))
}

fn directive(topic: &Topic) -> String {
    let also = if topic.also.is_empty() { String::new() } else { format!("; {}", topic.also) };
    format!("- {}: `{}`{also}", topic.before, topic.name)
}

/// The startup contract.
pub fn contract_text(register: &Register, topics: &[Topic]) -> String {
    let of = |is_wanted: fn(&str) -> bool| bullets(register.rules.iter().filter(|rule| in_contract(rule) && is_wanted(&rule.topic)));
    let mut lines = vec![
        "# Global engineering contract".to_string(),
        String::new(),
        "Made from the kit's rule register by `t rule --sync`; a rule comes in with `t rule`, never by hand here.".to_string(),
        String::new(),
        "## Using the kit".to_string(),
    ];
    lines.extend(of(|topic| topic == KIT_TOPIC));
    lines.extend([String::new(), "## Every turn".to_string()]);
    lines.extend(of(|topic| topic != KIT_TOPIC));
    lines.extend([String::new(), "## Read the rules before the work: `q rules <topic>`".to_string()]);
    lines.extend(topics.iter().map(directive));
    lines.join("\n") + "\n"
}

pub fn tier_1_chars(register: &Register, topics: &[Topic]) -> usize {
    contract_text(register, topics).chars().count() + main_lines(register).join("\n").chars().count()
}

/// A definition with its section about waiting made new, or without one when its agent runs nothing. The shared section is
/// the last of that name: one before it is the agent's own.
fn with_wait_rule(text: &str, wait_rule: &str) -> String {
    let Some(start) = text.rfind(WAIT_HEAD) else { return text.to_string() };
    let end = text[start + 1..].find("\n## ").map_or(text.len(), |length| start + 1 + length);
    let section = if text.contains(RUNS_NOTHING) { String::new() } else { format!("\n{}\n", wait_rule.trim_end()) };
    format!("{}{section}{}", &text[..start], &text[end..])
}

/// A definition with its table of replacements and its rules made new, `None` for one that has no rules.
fn definition(text: &str, rules: &str) -> Option<String> {
    let rules_at = text.find(TITLE_HEAD)?;
    let end = text[rules_at..].find("\n\n").map_or(text.len(), |length| rules_at + length);
    let table_head = REPLACEMENT_TITLE.split('?').next().unwrap_or(REPLACEMENT_TITLE);
    let start = text[..rules_at].find(table_head).unwrap_or(rules_at);
    Some(format!("{}{}\n\n{rules}{}", &text[..start], replacement_table_text(), &text[end..]))
}

/// Every file made from the register, by its path in the kit, with the text it is to have.
pub fn made_files(kit_root: &str, register: &Register) -> Result<Vec<(String, String)>, String> {
    let topics = read_topics(kit_root, register)?;
    let mut files = vec![(CONTRACT.to_string(), contract_text(register, &topics)), (MAIN_TEXT.to_string(), main_lines(register).join("\n") + "\n")];
    let env = Env::default();
    let definitions = Definitions { env: &env, kit_root };
    let wait_rule = fs::read_to_string(at(kit_root, WAIT_RULE)).map_err(|error| format!("{WAIT_RULE}: {error}"))?;
    let folder = at(kit_root, AGENTS);
    let mut names: Vec<String> = fs::read_dir(&folder)
        .map_err(|error| format!("{folder}: {error}"))?
        .flatten()
        .filter_map(|entry| entry.file_name().to_string_lossy().strip_suffix(".md").map(str::to_string))
        .collect();
    names.sort();
    for name in names {
        let below = format!("{AGENTS}/{name}.md");
        let text = fs::read_to_string(at(kit_root, &below)).map_err(|error| format!("{below}: {error}"))?;
        let rules = agent_lines(register, reader_of(&definitions, "", &name)).join("\n");
        files.extend(definition(&text, &rules).map(|text| (below, with_wait_rule(&text, &wait_rule))));
    }
    Ok(files)
}

/// The made files that differ from what the register says.
pub fn stale_files(kit_root: &str, register: &Register) -> Result<Vec<(String, String)>, String> {
    let is_stale = |(below, text): &(String, String)| fs::read_to_string(at(kit_root, below)).ok().as_ref() != Some(text);
    Ok(made_files(kit_root, register)?.into_iter().filter(is_stale).collect())
}

/// Writes them, and gives their names.
pub fn sync(kit_root: &str, register: &Register) -> Result<Vec<String>, String> {
    let stale = stale_files(kit_root, register)?;
    for (below, text) in &stale {
        fs::write(at(kit_root, below), text).map_err(|error| format!("{below}: {error}"))?;
    }
    Ok(stale.into_iter().map(|(below, _)| below).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_definition_keeps_everything_but_its_table_and_rules() {
        let table = replacement_table_text();
        let old = format!("---\nname: a\n---\n\n{}\n- old\n\n{TITLE_HEAD}every agent) ===\n- old\n\nYou are.\n\n## More\n", REPLACEMENT_TITLE);
        let new = definition(&old, "RULES").unwrap();
        assert_eq!(new, format!("---\nname: a\n---\n\n{table}\n\nRULES\n\nYou are.\n\n## More\n"));
        assert_eq!(definition("no rules", "RULES"), None);
    }

    #[test]
    fn the_section_about_waiting_is_made_new_and_left_out_where_nothing_runs() {
        let old = |head: &str| format!("---\nname: a{head}---\n\nYou.\n\n## Waiting on builds and tests (x)\nold\n\n## Search\nq\n");
        let rule = "## Waiting on builds and tests (y)\nnew\n";
        assert_eq!(with_wait_rule(&old("\n"), rule), "---\nname: a\n---\n\nYou.\n\n## Waiting on builds and tests (y)\nnew\n\n## Search\nq\n");
        assert_eq!(with_wait_rule(&old("\nruns: nothing\n"), rule), "---\nname: a\nruns: nothing\n---\n\nYou.\n\n## Search\nq\n");
        assert_eq!(with_wait_rule("You.\n", rule), "You.\n");
    }
}

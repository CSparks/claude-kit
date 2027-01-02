//! `q rules`: the topics of the kit's rules on one screen; `q rules <topic>`: every rule of one in full, with what it comes
//! from and his words out of the decisions behind it. A rule's own id prints that rule alone.

use kit_base::local_path::LocalPath;
use kit_base::{jstext, local_files};
use kit_store::rules::{read_topics, Reader, Register, Rule, Topic, NONE};
use regex::Regex;
use std::sync::LazyLock;

use crate::ctx::Ctx;
use crate::{item_file, Stop};

/// The most characters of his words shown for one decision; the rest is a `q show` away.
const WORDS_SHOWN: usize = 700;

static HIS_WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?ms)^\*\*Maintainer:\*\*(.*?)(?:\n\n|\z)").expect("a pattern of this crate compiles"));
static DECISION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z]+-D\d+$").expect("a pattern of this crate compiles"));

fn overview(register: &Register, topics: &[Topic]) -> String {
    let count = |topic: &Topic| register.rules.iter().filter(|rule| rule.topic == topic.name).count();
    let rows = topics.iter().map(|topic| format!("  {:<11}{:>3}  {}\n", topic.name, count(topic), topic.before)).collect::<String>();
    format!("The kit's rules by topic, and the work each is read before. `q rules <topic>` prints every rule in full.\n{rows}A new rule: `q rules kit`, then `t rule`.\n")
}

/// What he said in the decisions a rule comes from.
fn his_words(ctx: &Ctx, rule: &Rule, root: &LocalPath) -> Vec<String> {
    let of = |id: &str| {
        let text = local_files::read(&item_file::find(ctx, id, root)?).ok()?;
        let text = String::from_utf8_lossy(&text).replace("\r\n", "\n");
        let words = jstext::trim(&HIS_WORDS.captures(&text)?[1]).split_whitespace().collect::<Vec<_>>().join(" ");
        let shown: String = words.chars().take(WORDS_SHOWN).collect();
        let rest = if shown.len() < words.len() { format!(" … (q show {id})") } else { String::new() };
        (!shown.is_empty()).then(|| format!("  His words ({id}): {shown}{rest}"))
    };
    rule.source.split(',').filter(|id| DECISION.is_match(id)).filter_map(of).collect()
}

/// When and to whom the rule is given, and what enforces it.
fn about(rule: &Rule) -> String {
    let readers = if rule.readers.len() == Reader::ALL.len() { String::new() } else { format!(", {}", rule.readers.iter().map(|one| one.name()).collect::<Vec<_>>().join(" and ")) };
    let when = match rule.tier {
        1 => "every start".to_string(),
        2 => format!("shown at {}", rule.acts.iter().map(|act| act.name()).collect::<Vec<_>>().join(", ")),
        _ => "looked up".to_string(),
    };
    let gate = if rule.gate == NONE { "no check".to_string() } else { format!("check {}", rule.gate) };
    format!("  [{}: {when}; {} projects{readers}; {gate}; from {}]", rule.id, rule.project.name(), rule.source)
}

fn in_full(ctx: &Ctx, rule: &Rule, topic: &Topic, root: &LocalPath) -> String {
    let full = topic.full(&rule.id).map(|text| text.lines().map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n"));
    let parts = std::iter::once(format!("- {}", rule.line)).chain([about(rule)]).chain(full).chain(his_words(ctx, rule, root));
    parts.collect::<Vec<_>>().join("\n") + "\n"
}

pub fn rules(ctx: &Ctx, args: &[String], root: &LocalPath) -> Result<String, Stop> {
    let register = Register::read(&ctx.kit_root).map_err(Stop::message)?;
    let topics = read_topics(&ctx.kit_root, &register).map_err(Stop::message)?;
    let Some(asked) = args.first().map(|name| name.to_lowercase()) else { return Ok(overview(&register, &topics)) };
    let topic_of = |name: &str| topics.iter().find(|topic| topic.name == name);
    if let Some(topic) = topic_of(&asked) {
        let also = if topic.also.is_empty() { String::new() } else { format!(" Also: {}.", topic.also) };
        let whole: Vec<String> = register.rules.iter().filter(|rule| rule.topic == topic.name).map(|rule| in_full(ctx, rule, topic, root)).collect();
        return Ok(format!("{} (read before: {}).{also}\n\n{}", topic.title, topic.before, whole.join("\n")));
    }
    let one = register.rules.iter().find(|rule| rule.id == asked).and_then(|rule| Some((rule, topic_of(&rule.topic)?)));
    one.map(|(rule, topic)| in_full(ctx, rule, topic, root)).ok_or_else(|| Stop::Refused(format!("q rules: no topic or rule '{asked}'.\n{}", overview(&register, &topics).trim_end())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;
    use kit_base::Env;

    const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    const SCREEN_LINES: usize = 24;

    fn ask(store: &TempDir, words: &[&str]) -> Result<String, Stop> {
        let env = Env::from_pairs([("CLAUDE_KIT_REGISTRY", store.path("registry.json").as_str()), ("CLAUDE_HOME", &store.path("home"))]);
        let args: Vec<String> = words.iter().map(|word| (*word).to_string()).collect();
        rules(&Ctx::new(env, store.path("kit"), KIT.to_string()), &args, &LocalPath::full(&store.path("kit")).unwrap())
    }

    fn store() -> TempDir {
        let dir = TempDir::new("q-rules");
        dir.write("registry.json", "{}\n");
        dir.write("kit/.ai/config.yml", "ids:\n  key: \"KIT\"\n");
        dir.write("kit/.ai/decisions/KIT-D175-quiet.md", "---\nid: KIT-D175\ntitle: Quiet\n---\n\n**Decision:** x\n\n**Maintainer:** \"Check the CPU\nfirst.\"\n\n**Why:** y\n");
        dir
    }

    #[test]
    fn the_topics_fit_one_screen_and_each_says_when_it_is_read() {
        let said = ask(&store(), &[]).unwrap();
        assert!(said.lines().count() <= SCREEN_LINES && said.contains("  dispatch ") && said.contains("Starting, briefing or resuming an agent"), "{said}");
    }

    #[test]
    fn a_topic_prints_each_rule_with_its_full_text_and_his_words() {
        let said = ask(&store(), &["Measuring"]).unwrap();
        assert!(said.contains("- Before any benchmark or performance check make sure nothing builds"), "{said}");
        assert!(said.contains("His words (KIT-D175): \"Check the CPU first.\"") && said.contains("[quiet-machine: shown at measure;"), "{said}");
        assert!(said.contains("wake it and connect Wi-Fi"), "the full text of a rule with more to say: {said}");
    }

    #[test]
    fn a_rule_is_printed_by_its_id_and_an_unknown_word_gives_the_topics() {
        assert_eq!(ask(&store(), &["quiet-machine"]).unwrap().matches("\n  [").count(), 1);
        assert!(matches!(ask(&store(), &["zoo"]), Err(Stop::Refused(said)) if said.contains("no topic or rule 'zoo'") && said.contains("dispatch")));
    }
}

//! `t rule`: a tooling or process rule comes into the kit's register, and the files that carry the rules are made new. It
//! writes in the kit's checkout whatever project it is called from, and leaves the commit to the caller.

use kit_store::kit_checkout::is_kit_checkout;
use kit_store::registry::kit_repo;
use kit_store::rules::add::add;
use kit_store::rules::render::{stale_files, sync};
use kit_store::rules::{Act, Kind, Reader, Register, Rule, NONE};

use crate::{usage, Done, Stop, Task};

const FLAGS: [&str; 13] = ["id", "topic", "tier", "act", "project", "reader", "gate", "source", "file", "notDup", "sync", "check", "root"];

fn own(why: String) -> Stop {
    Stop::failed(format!("t rule: {why}"))
}

fn kit(task: &Task) -> Result<String, Stop> {
    let named = task.flags.text("root").map(|_| task.root.clone()).or_else(|| kit_repo(&task.call.env));
    named.filter(|root| is_kit_checkout(std::path::Path::new(root))).ok_or_else(|| own("this machine names no checkout of the kit to write in".to_string()))
}

fn each<T>(task: &Task, flag: &str, parse: fn(&str) -> Result<T, String>) -> Result<Vec<T>, Stop> {
    task.flags.list(flag).iter().map(|name| parse(name)).collect::<Result<_, _>>().map_err(|why| own(format!("--{flag}: {why}")))
}

/// The rule the command line describes: shown with its work when it names an act, else looked up.
fn described(task: &Task) -> Result<Rule, Stop> {
    let line = kit_base::jstext::trim(&task.words(0)).to_string();
    let named = |flag: &str| task.flags.text(flag).map(str::to_string);
    let (Some(id), Some(topic), Some(source), false) = (named("id"), named("topic"), named("source"), line.is_empty()) else {
        return Err(Stop::misused(usage::RULE));
    };
    let acts = each(task, "act", Act::parse)?;
    let readers = each(task, "reader", Reader::parse)?;
    let tier = match (task.flags.text("tier"), acts.is_empty()) {
        (None, false) => 2,
        (None, true) => 3,
        (Some("1"), true) => 1,
        (Some("2"), false) => 2,
        (Some("3"), true) => 3,
        _ => return Err(own("--tier is 1, 2 or 3, and --act goes with tier 2 alone".to_string())),
    };
    Ok(Rule {
        id,
        tier,
        topic,
        project: task.flags.text("project").map_or(Ok(Kind::Any), Kind::parse).map_err(|why| own(format!("--project: {why}")))?,
        acts,
        readers: if readers.is_empty() { Reader::ALL.to_vec() } else { readers },
        gate: named("gate").unwrap_or_else(|| NONE.to_string()),
        source,
        line,
    })
}

pub fn rule(task: &mut Task) -> Done {
    if let Some(stray) = task.flags.stray(&FLAGS) {
        return Err(Stop::misused(format!("t rule: unsupported flag --{stray}\n{}", usage::RULE)));
    }
    let kit = kit(task)?;
    if task.flags.is_given("check") {
        let stale: Vec<String> = stale_files(&kit, &Register::read(&kit).map_err(own)?).map_err(own)?.into_iter().map(|(file, _)| file).collect();
        return if stale.is_empty() { task.say("rule: every file made from the register is up to date"); Ok(()) } else { Err(own(format!("made from an older register: {}", stale.join(", ")))) };
    }
    let written = if task.flags.is_given("sync") {
        sync(&kit, &Register::read(&kit).map_err(own)?)
    } else {
        let rule = described(task)?;
        let full = task.file_text()?;
        add(&kit, &rule, full.as_deref(), &task.flags.list("notDup")).inspect(|_| task.say(format!("rule: {} -> tier {}, topic {}", rule.id, rule.tier, rule.topic)))
    }
    .map_err(own)?;
    let files = if written.is_empty() { "nothing to write".to_string() } else { format!("wrote {}", written.join(", ")) };
    task.say(format!("rule: {files}{}", if written.is_empty() { "" } else { "; commit them in the kit" }));
    Ok(())
}

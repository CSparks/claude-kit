//! `t red-by-design`: the list of tests that stay red on purpose, each under the decision or ticket that says so
//! (scripts/t/red-by-design.mjs).

use kit_store::questions::red_by_design::{age_days, read_entries, remove_entry, write_entry, RedEntry, Wish, STALE_DAYS};

use crate::{usage, Done, Stop, Task};

fn line(entry: &RedEntry, now_ms: i64) -> String {
    let age = age_days(entry, now_ms);
    let days = age.map_or_else(|| "NaN".to_string(), |days| days.to_string());
    let stale = if age.is_some_and(|days| days > STALE_DAYS) { ", stale" } else { "" };
    format!("{} ({days}d{stale}) {}; fix: {}; {}", entry.test, entry.decided_by.join(", "), entry.owner, entry.reason)
}

pub fn red_by_design(task: &mut Task) -> Done {
    let (action, test, now_ms) = (task.word(0).to_string(), task.words(1), task.call.now_ms);
    let env = &task.call.env;
    let said = match action.as_str() {
        "list" => {
            let lines: Vec<String> = read_entries(&task.root).iter().map(|entry| line(entry, now_ms)).collect();
            if lines.is_empty() { "red-by-design: no entries".to_string() } else { lines.join("\n") }
        }
        "add" if !test.is_empty() => {
            let text = |name: &str| task.flags.text(name).unwrap_or_default();
            let wish = Wish { test: &test, decided_by: &task.flags.list("decidedBy"), reason: text("reason"), owner: text("owner") };
            let done = write_entry(env, &task.root, &wish, now_ms).map_err(Stop::failed)?;
            format!("red-by-design: {test} {} -> {} ({})", if done.is_renewed { "renewed" } else { "added" }, task.relative(&done.file), done.date)
        }
        "remove" if !test.is_empty() => {
            let file = remove_entry(env, &task.root, &test, now_ms).map_err(Stop::failed)?;
            format!("red-by-design: {test} removed ({})", task.relative(&file))
        }
        _ => return Err(Stop::misused(usage::RED_BY_DESIGN)),
    };
    task.say(said);
    Ok(())
}

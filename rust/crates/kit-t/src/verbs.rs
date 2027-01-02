//! Which code answers a verb, and the verbs that are one step over it.

use kit_base::identity::resolve_user;
use kit_base::jstext::trim;
use kit_store::js::iso_string;
use kit_store::questions::uat_day::{record_elsewhere, record_handoff, uat_log, uat_root, ELSEWHERE_USAGE, RECORD_USAGE};
use kit_store::t_session::{edit_session, write_session, Edit, WriteOptions};

use crate::filing::ask_again;
use crate::item_file::{find, find_with_front};
use crate::{comments, config, config_edit, create, criteria, decision, edit, files, inbox, link, move_item, new, questions, receipt, red_tests, rule, status};
use crate::{thrown, usage, Done, Stop, Task};

/// The options a comment takes: any other is likely meant for another verb.
const COMMENT_FLAGS: [&str; 3] = ["author", "file", "root"];

pub fn act(verb: &str, task: &mut Task) -> Done {
    match verb {
        "notes" => edit::notes(task),
        "edit" => edit::edit(task),
        "session" => session(task),
        "uat" => uat(task),
        "note" | "epic" | "request" | "question" => create::create(task, verb),
        "new" => new::new(task),
        "triage" => inbox::triage(task),
        "decide" => decision::decide(task),
        "revise" => decision::revise(task),
        "sign" => decision::sign(task),
        "status" => status::status(task),
        "tick" | "untick" => tick(task, verb),
        "criterion" => criterion(task),
        "link" | "unlink" => link::act(task, verb),
        "files" => files::files(task),
        "comment" => comment(task),
        "ack" => ack(task),
        "asked" => asked(task),
        "ask" => questions::ask(task),
        "resolve" => questions::resolve(task),
        "move" => move_item::move_item(task),
        "receipt" => receipt::receipt(task),
        "red-by-design" => red_tests::red_by_design(task),
        "rule" => rule::rule(task),
        "config" => config_edit::config(task),
        _ => Err(Stop::misused(format!("t: unknown subcommand '{verb}'\n{}", usage::ALL))),
    }
}

fn session(task: &mut Task) -> Done {
    let now = task.call.now_ms;
    let has_file = task.flags.text("file").is_some();
    let fix = task.flags.fix.clone();
    let edit = match (&fix, task.flags.text("drop")) {
        (Some((old, new)), _) => Some(Edit::Fix { old, new }),
        (None, Some(drop)) => Some(Edit::Drop(drop)),
        (None, None) => None,
    };
    let (path, said, backup, moved) = if let Some(edit) = edit {
        let done = edit_session(&task.root, &edit, task.flags.is_given("all"), now, &task.call.env).map_err(thrown)?;
        let said = match edit {
            Edit::Fix { .. } => "fixed".to_string(),
            Edit::Drop(_) => format!("dropped {} {}", done.changed, if done.changed == 1 { "entry" } else { "entries" }),
        };
        (done.path, said, done.backup, 0)
    } else {
        let (append, replace) = (task.flags.is_given("append"), task.flags.is_given("replace"));
        if replace && !has_file {
            return Err(Stop::misused(usage::SESSION));
        }
        let text = task.file_text()?.unwrap_or_else(|| task.words(0));
        let options = WriteOptions { append, replace, from_file: has_file, now_ms: now, backup: true };
        let done = write_session(&task.root, &text, &options, &task.call.env).map_err(thrown)?;
        let how = if replace { "replaced" } else if append { "appended" } else { "noted" };
        (done.path, format!("{how} ({} lines)", done.lines), done.backup, done.moved)
    };
    task.refresh();
    let kept = backup.map_or_else(String::new, |file| format!("; previous kept at {}", task.relative(&file)));
    let rolled = match moved {
        0 => String::new(),
        n => format!("; {n} older {} moved to .ai/SESSION-ARCHIVE.md", if n == 1 { "entry" } else { "entries" }),
    };
    let path = task.relative(&path);
    task.say(format!("session: {path} {said}{kept}{rolled}"));
    Ok(())
}

fn uat(task: &mut Task) -> Done {
    let [run, what] = ["run", "do"].map(|flag| task.flags.text(flag).map(str::to_string));
    let elsewhere = task.flags.raw("elsewhere").map(str::to_string);
    let is_whole = if elsewhere.is_some() { run.is_none() && what.is_none() } else { run.is_some() && what.is_some() };
    if !is_whole {
        return Err(Stop::misused(format!("usage: {RECORD_USAGE} | {ELSEWHERE_USAGE}")));
    }
    // From a submodule too, the record goes to the project whose work is counted.
    let target = if task.flags.text("root").is_some() { task.root.clone() } else { uat_root(&task.root, &task.call.env) };
    let (env, now) = (&task.call.env, task.call.now_ms);
    match elsewhere {
        Some(words) => record_elsewhere(env, &target, &words, now),
        None => record_handoff(env, &target, &run.unwrap_or_default(), &what.unwrap_or_default(), now),
    }
    .map_err(Stop::failed)?;
    task.say(format!("uat: handoff recorded {} -> {}", iso_string(now), uat_log(&target)));
    Ok(())
}

fn tick(task: &mut Task, verb: &str) -> Done {
    let id = task.word(0).to_string();
    let Some(selector) = task.rest.get(1).cloned().filter(|_| !id.is_empty()) else {
        return Err(Stop::misused(format!("usage: t {verb} <id> <ordinal|substring> [--note \"…\"]")));
    };
    let checked = verb == "tick";
    let mut item = find_with_front(&task.root, &id).map_err(thrown)?;
    let done = criteria::set(&item.rest, &selector, checked, task.flags.text("note"), &id, task.call.now_ms).map_err(thrown)?;
    item.rest = done.body;
    item.save(task.call).map_err(thrown)?;
    task.refresh();
    task.say(format!("{verb}: {id} {} {}", if checked { '✓' } else { '↺' }, done.criterion));
    Ok(())
}

fn criterion(task: &mut Task) -> Done {
    let (id, text) = (task.word(0).to_string(), task.words(1));
    if id.is_empty() || trim(&text).is_empty() {
        return Err(Stop::misused(usage::CRITERION));
    }
    let mut item = find_with_front(&task.root, &id).map_err(thrown)?;
    let done = criteria::add(&item.rest, &text, &id, task.call.now_ms).map_err(thrown)?;
    item.rest = done.body;
    item.save(task.call).map_err(thrown)?;
    task.refresh();
    task.say(format!("criterion: {id} + {}", done.criterion));
    Ok(())
}

fn comment(task: &mut Task) -> Done {
    if let Some(stray) = task.flags.stray(&COMMENT_FLAGS) {
        return Err(Stop::misused(format!("t comment: unsupported flag --{stray} (takes --author, --file, --root)")));
    }
    let id = task.word(0).to_string();
    let text = task.file_text()?.map_or_else(|| task.words(1), |text| trim(&text).to_string());
    if id.is_empty() || trim(&text).is_empty() {
        return Err(Stop::misused(usage::COMMENT));
    }
    let given = task.flags.text("author").map(str::to_string);
    let author = given.unwrap_or_else(|| match task.call.env.non_empty("CLAUDECODE") {
        Some(_) => "claude".to_string(),
        None => resolve_user(&task.call.env, task.registry.user.as_str()),
    });
    let author = trim(&author).to_string();
    if author.is_empty() {
        return Err(thrown("t comment: --author <who> is required"));
    }
    let added = comments::post(task.call, &task.root, &id, &author, &text).map_err(thrown)?;
    task.refresh();
    let called: Vec<String> = added.mentions.iter().map(|name| format!("@{name}")).collect();
    let called = if called.is_empty() { String::new() } else { format!(" — mentions {}", called.join(" ")) };
    task.say(format!("comment: {id}#{} by @{author}{}{called}", added.number, if added.is_long { " (body → Notes)" } else { "" }));
    Ok(())
}

fn asked(task: &mut Task) -> Done {
    let id = task.word(0).to_string();
    if id.is_empty() {
        return Err(Stop::misused(usage::ASKED));
    }
    let item = find(&task.root, &id).map_err(thrown)?;
    let note = task.flags.text("note").unwrap_or("asked again");
    let done = ask_again(task.call, &item.path, note, &config::read(&task.ai()).priorities).map_err(thrown)?;
    task.refresh();
    task.say(format!("asked: {} asked {}x, priority {} -> {}", item.field("id"), done.times, done.from, done.to));
    Ok(())
}

fn ack(task: &mut Task) -> Done {
    let reference = task.word(0).to_string();
    if reference.is_empty() {
        return Err(Stop::misused(usage::ACK));
    }
    let agent = trim(task.flags.text("agent").unwrap_or_default()).to_string();
    if agent.is_empty() {
        return Err(thrown("t ack: --agent <name> is required"));
    }
    let (reference, already) = comments::read_by(task.call, &task.root, &reference, &agent).map_err(thrown)?;
    task.say(format!("ack: {reference} by {agent}{}", if already { " (already acked)" } else { "" }));
    Ok(())
}

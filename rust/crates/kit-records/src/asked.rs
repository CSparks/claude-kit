//! `asked`: the questions the maintainer asks and their answers, outside any session. The store is
//! `<claude home>/claude-kit-asked/`; [`hook_reply_rules::asked_store`] holds its format.

use hook_reply_rules::asked_notify::{answered, desktop};
use hook_reply_rules::asked_page::{questions_url, write_page};
use hook_reply_rules::asked_scan::NewQuestion;
use hook_reply_rules::asked_store::{self as store, asked_dir, Record};
use hook_reply_rules::project_name::project_name_for;
use kit_base::iso_time::iso_string;
use kit_base::paths::git_root;
use kit_store::command::{Answer, Call, FAILED};
use kit_store::questions::js::utf16_prefix;
use kit_store::registry::{read_registry, registry_path};

use crate::{refused, said};

const USAGE: &str = "usage: asked answer <id> <text> | dismiss <id> [why] | list [--all] | add --words W ... | seen | notify on|off | page";
const SESSION_ENVS: [&str; 2] = ["CLAUDE_SESSION_ID", "CLAUDE_CODE_SESSION_ID"];
const NO_SESSION: &str = "cli";
/// The session and the source of a question recorded by hand.
const BACKFILL: &str = "backfill";
const SHOWN_UNITS: usize = 160;
const MINUTE_UNITS: usize = 16;
/// What an id that was not given is called.
const NO_ID: &str = "undefined";

type Said = Result<String, String>;

struct Asked<'a> {
    call: &'a Call,
    dir: String,
    rest: Vec<&'a str>,
}

fn line(record: &Record) -> String {
    let asked = utf16_prefix(&record.asked, MINUTE_UNITS).replacen('T', " ", 1);
    format!("{}  {:<9} {}  {asked}  {}", record.id, record.status(), record.project, utf16_prefix(&record.words, SHOWN_UNITS))
}

impl Asked<'_> {
    fn now(&self) -> String {
        iso_string(self.call.now_ms)
    }

    fn session(&self) -> &str {
        SESSION_ENVS.iter().find_map(|name| self.call.env.non_empty(name)).unwrap_or(NO_SESSION)
    }

    fn id(&self) -> &str {
        self.rest.first().unwrap_or(&NO_ID)
    }

    fn after_id(&self) -> String {
        self.rest.get(1..).unwrap_or_default().join(" ")
    }

    /// The word after `--name`, whatever it is.
    fn option(&self, name: &str) -> Option<&str> {
        let at = self.rest.iter().position(|word| word.strip_prefix("--") == Some(name))?;
        self.rest.get(at + 1).copied()
    }

    fn given(&self, name: &str) -> Option<&str> {
        self.option(name).filter(|value| !value.is_empty())
    }

    fn write_page(&self) -> Result<(), String> {
        write_page(&self.dir, &self.call.env).map_err(|why| why.to_string())
    }

    fn answer(&self) -> Said {
        let record = store::answer_question(&self.dir, self.id(), &self.after_id(), self.session(), &self.now())?;
        self.write_page()?;
        answered(&self.dir, &record, |title, body| desktop(&self.dir, title, body, &self.call.env));
        let count = record.answers.len();
        Ok(format!("answered {} ({count} answer{} on record)", record.id, if count == 1 { "" } else { "s" }))
    }

    fn dismiss(&self) -> Said {
        let record = store::dismiss_question(&self.dir, self.id(), &self.after_id(), self.session(), &self.now())?;
        self.write_page()?;
        Ok(format!("dismissed {}", record.id))
    }

    fn list(&self) -> String {
        let all = self.rest.contains(&"--all");
        let lines: Vec<String> = store::read_state(&self.dir).records.iter().filter(|r| all || r.status() == "open").map(line).collect();
        if lines.is_empty() { "no open questions".to_string() } else { lines.join("\n") }
    }

    fn current_project(&self) -> String {
        let root = git_root(&self.call.cwd, &self.call.env);
        let root = if root.is_empty() { &self.call.cwd } else { &root };
        project_name_for(root, &read_registry(&registry_path(&self.call.env)))
    }

    fn add(&self) -> Said {
        let words = self.given("words").ok_or("asked add needs --words \"<the question as written>\"")?;
        let project = self.given("project").map_or_else(|| self.current_project(), str::to_string);
        let message = self.given("message").unwrap_or(words);
        let at = self.option("at").map(str::to_string);
        let question = NewQuestion { project: &project, session: BACKFILL, words, message, at, source: BACKFILL };
        let Some(record) = store::add_question(&self.dir, &question, self.call.now_ms).map_err(|why| why.to_string())? else {
            return Ok("already recorded".to_string());
        };
        if let Some(answer) = self.given("answer") {
            let at = self.option("answered-at").map_or_else(|| self.now(), str::to_string);
            store::answer_question(&self.dir, &record.id, answer, BACKFILL, &at)?;
        }
        self.write_page()?;
        Ok(format!("recorded {}", record.id))
    }

    fn project(&self) -> Said {
        let (Some(id), Some(_)) = (self.rest.first().filter(|id| !id.is_empty()), self.rest.get(1).filter(|name| !name.is_empty())) else {
            return Err("asked project <id> <project name>".to_string());
        };
        let record = store::set_project(&self.dir, id, &self.after_id(), &self.now())?;
        self.write_page()?;
        Ok(format!("{} filed under {}", record.id, record.project))
    }

    fn seen(&self) -> Said {
        store::mark_seen(&self.dir, &self.now()).map_err(|why| why.to_string())?;
        self.write_page()?;
        Ok("all answers so far are marked seen".to_string())
    }

    fn notify(&self) -> Said {
        if let Some(word) = self.rest.first().filter(|word| matches!(**word, "on" | "off")) {
            store::write_config(&self.dir, *word == "on").map_err(|why| why.to_string())?;
        }
        Ok(format!("desktop notification: {}", if store::read_config(&self.dir) { "on" } else { "off" }))
    }

    fn page(&self) -> Said {
        self.write_page()?;
        Ok(questions_url(&self.dir, &self.call.env))
    }
}

pub fn run(call: &Call) -> Option<Answer> {
    let mut words = call.args.iter().map(String::as_str);
    let verb = words.next().unwrap_or_default();
    let asked = Asked { call, dir: asked_dir(&call.env), rest: words.collect() };
    let answer = match verb {
        "answer" => asked.answer(),
        "dismiss" => asked.dismiss(),
        "list" => Ok(asked.list()),
        "add" => asked.add(),
        "project" => asked.project(),
        "seen" => asked.seen(),
        "notify" => asked.notify(),
        "page" => asked.page(),
        _ => Err(USAGE.to_string()),
    };
    Some(answer.map_or_else(|why| refused(FAILED, &format!("asked: {why}")), |text| said(&text)))
}

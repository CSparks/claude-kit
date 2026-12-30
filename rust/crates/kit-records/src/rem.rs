//! `rem`: the recurring reminders of a project, one file each under `.ai/reminders/`. What a session start calls due is
//! read by [`kit_store::reminders`]. The state stands in the files, so it travels with the repo.

use kit_base::iso_time::iso_string;
use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_base::time::MS_PER_DAY;
use kit_base::{local_files, paths};
use kit_store::command::{file_error, Answer, Call, FAILED};
use kit_store::frameworks::cap_routing::{match_project, project_table};
use kit_store::registry::{read_registry, registry_path};
use kit_store::reminders::{positive_int, read_reminders, reminder_files, Reminder, DEFAULT_EVERY};
use kit_store::store_writes::write_as_verb;
use kit_store::tickets::frontmatter::{set_field, split_frontmatter};
use kit_store::tickets::md_body::append_under_section;
use kit_t::slug;

use crate::{refused, said};

const USAGE: &str = "usage: rem <add|list|done|snooze|disable|enable> ... [--project <name>]";
const ID_DIGITS: usize = 3;
const DAY_LETTERS: usize = 10;
const MINUTES: std::ops::Range<usize> = 11..16;
/// The end of an ISO time that a reminder does not keep: `.123Z`.
const MILLIS_LETTERS: usize = 5;
/// What a word that was not given is called.
const NOTHING: &str = "undefined";

type Said = Result<String, String>;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// Takes `--name value` and `--name=value` out of the words. The last one holds; none when the line ends after the name.
fn take(words: &mut Vec<String>, names: [&str; 2]) -> Option<String> {
    let mut found = None;
    let mut given = std::mem::take(words).into_iter();
    while let Some(word) = given.next() {
        if let Some(value) = word.strip_prefix(names[0]).and_then(|rest| rest.strip_prefix('=')) {
            found = Some(value.to_string());
        } else if names.contains(&word.as_str()) {
            found = given.next();
        } else {
            words.push(word);
        }
    }
    found
}

struct Rem<'a> {
    call: &'a Call,
    /// The folder of the reminders.
    dir: String,
    project: String,
    words: Vec<String>,
}

impl<'a> Rem<'a> {
    fn of(call: &'a Call, mut words: Vec<String>) -> Result<Rem<'a>, String> {
        let table = project_table(&read_registry(&registry_path(&call.env)));
        let named = take(&mut words, ["--project", "-p"]).filter(|name| !name.is_empty());
        let (ai, project) = match named {
            Some(name) => {
                let known = || Some(table.iter().map(|project| project.name.as_str()).collect::<Vec<_>>().join(", ")).filter(|known| !known.is_empty());
                let found = match_project(&table, &name);
                let found = found.ok_or_else(|| format!("--project \"{name}\" matches no registered project. Known: {}", known().unwrap_or_else(|| "(registry empty)".to_string())))?;
                (found.ai_dir.clone(), found.name.clone())
            }
            None => {
                let root = paths::store_root(&call.cwd).ok_or_else(|| format!("no .ai/ found above {} — pass --project <name> or run init-project.mjs first.", call.cwd))?;
                let ai = join(&[&root, ".ai"]);
                let full = |path: &str| jspath::resolve(Style::native(), &call.cwd, &[path]);
                let known = table.iter().find(|project| full(&project.ai_dir) == full(&ai)).map(|project| project.name.clone());
                (ai, known.unwrap_or_else(|| jspath::basename(Style::native(), &root).to_string()))
            }
        };
        Ok(Rem { call, dir: join(&[&ai, "reminders"]), project, words })
    }

    fn now(&self) -> String {
        let now = iso_string(self.call.now_ms);
        format!("{}Z", &now[..now.len() - MILLIS_LETTERS])
    }

    fn today(&self) -> String {
        self.now()[..DAY_LETTERS].to_string()
    }

    fn stamp(&self) -> String {
        format!("{} {}", self.today(), &self.now()[MINUTES])
    }

    fn write(&self, path: &str, text: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|why| file_error(&why, "mkdir", &self.dir))?;
        write_as_verb(&self.call.env, path, text, self.call.now_ms).map_err(|why| file_error(&why, "open", path))
    }

    fn next_id(&self) -> String {
        let number = |file: &String| file.strip_prefix("REM-").and_then(positive_int);
        let highest = reminder_files(&self.dir).iter().filter_map(number).max().unwrap_or(0);
        format!("REM-{:0ID_DIGITS$}", highest + 1)
    }

    fn add(mut self) -> Said {
        let every = take(&mut self.words, ["--every", "-e"]);
        let runbook = take(&mut self.words, ["--runbook", "-r"]).filter(|text| !text.is_empty());
        // The title is one line of the file's head.
        let title = self.words.join(" ").split(['\n', '\r']).map(trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ");
        if title.is_empty() {
            return Err("add: a non-empty \"<title>\" is required (rem add \"<title>\" --every <days>).".to_string());
        }
        let every = match every {
            Some(text) => positive_int(&text).ok_or_else(|| format!("add: --every must be a positive integer (got \"{text}\")."))?,
            None => DEFAULT_EVERY,
        };
        let id = self.next_id();
        let name = format!("{id}-{}.md", slug(&title, "reminder"));
        let runbook = runbook.unwrap_or_else(|| "<what doing this reminder means — commands, links, context>".to_string());
        // Done today: the first round is due after a whole one, not at once.
        let (now, today, stamp) = (self.now(), self.today(), self.stamp());
        let text = format!(
            "---\nid: {id}\ntitle: {title}\nevery_days: {every}\nlast_done: {today}\nsnooze_until:\nenabled: true\nlinks: []\ncreated: {now}\nupdated: {now}\n---\n\n## Runbook\n{runbook}\n\n## History\n- [{stamp}] (created)\n"
        );
        self.write(&join(&[&self.dir, &name]), &text)?;
        Ok(format!("reminder {id} -> {}/reminders/{name} (every {every}d; first nag in {every}d)", self.project))
    }

    fn list(&self) -> Said {
        let is_all = self.words.iter().any(|word| word == "--all" || word == "-a");
        let mut found: Vec<Reminder> = read_reminders(&self.dir).into_iter().filter(|reminder| is_all || reminder.is_enabled).collect();
        if found.is_empty() {
            return Ok(if is_all { "no reminders." } else { "no enabled reminders (try --all)." }.to_string());
        }
        let today = self.call.now_ms.div_euclid(MS_PER_DAY);
        found.sort_by_key(|reminder| (!reminder.is_enabled, reminder.due_day().unwrap_or(i64::MAX)));
        let state = |reminder: &Reminder| match reminder.due_day().map(|day| day - today) {
            _ if !reminder.is_enabled => "disabled".to_string(),
            None => "no last_done".to_string(),
            Some(days) if days > 0 => format!("in {days}d"),
            Some(_) if reminder.is_snoozed(today) => format!("snoozed→{}", reminder.snooze_until),
            Some(0) => "DUE today".to_string(),
            Some(days) => format!("DUE {}d overdue", -days),
        };
        let line = |reminder: &Reminder| format!("  {}  [{}]  every {}d  —  {}", reminder.id, state(reminder), reminder.every_days, reminder.title);
        Ok(found.iter().map(line).collect::<Vec<_>>().join("\n"))
    }

    fn id(&self, or: &str) -> Result<&str, String> {
        self.words.first().map(String::as_str).filter(|id| !id.is_empty()).ok_or_else(|| or.to_string())
    }

    /// Sets fields of a reminder's file and adds a line to its history; its id as the file has it.
    fn change(&self, id: &str, fields: &[(&str, &str)], history: &str) -> Said {
        let wanted = trim(id).to_uppercase();
        let found = read_reminders(&self.dir).into_iter().find(|reminder| reminder.id.to_uppercase() == wanted);
        let found = found.ok_or_else(|| format!("unknown reminder '{id}' — no file under .ai/reminders/ carries it (ids are minted by 'rem add', never guessed)."))?;
        let path = join(&[&self.dir, &found.file]);
        let text = local_files::read_text(&path).map_err(|why| file_error(&why, "open", &path))?;
        let has_crlf = text.contains("\r\n");
        let text = text.replace("\r\n", "\n");
        let parts = split_frontmatter(&text).ok_or_else(|| format!("{path} has no frontmatter"))?;
        let now = self.now();
        let head = fields.iter().chain([&("updated", now.as_str())]).fold(parts.fm.to_string(), |head, (key, value)| set_field(&head, key, value));
        let body = append_under_section(parts.rest, "History", &format!("- [{}] {history}", self.stamp()));
        let text = [parts.open, &head, parts.close, &body].concat();
        self.write(&path, &if has_crlf { text.replace('\n', "\r\n") } else { text })?;
        Ok(found.id)
    }

    fn done(&self) -> Said {
        let id = self.id("done: a reminder id is required (rem done REM-001).")?;
        let today = self.today();
        let id = self.change(id, &[("last_done", &today), ("snooze_until", "")], "(done)")?;
        Ok(format!("{id} done — last_done = {today}."))
    }

    fn snooze(&self) -> Said {
        let id = self.id("snooze: a reminder id is required (rem snooze REM-001 3).")?;
        let given = self.words.get(1).map_or(NOTHING, String::as_str);
        let until = |days: i64| {
            let until = iso_string(days.checked_mul(MS_PER_DAY)?.checked_add(self.call.now_ms)?);
            Some((days, until.get(..DAY_LETTERS)?.to_string()))
        };
        let (days, until) = positive_int(given).and_then(until).ok_or_else(|| format!("snooze: <days> must be a positive integer (got \"{given}\")."))?;
        let id = self.change(id, &[("snooze_until", &until)], &format!("(snoozed {days}d)"))?;
        Ok(format!("{id} snoozed {days}d — snooze_until = {until} (last_done unchanged)."))
    }

    fn switch(&self, is_on: bool) -> Said {
        let (verb, value) = if is_on { ("enable", "true") } else { ("disable", "false") };
        let id = self.id(&format!("{verb}: a reminder id is required."))?;
        let id = self.change(id, &[("enabled", value)], &format!("({verb}d)"))?;
        Ok(format!("{id} {verb}d."))
    }
}

fn answer(call: &Call) -> Said {
    if call.args.is_empty() {
        return Err(USAGE.to_string());
    }
    let mut rem = Rem::of(call, call.args.clone())?;
    let verb = if rem.words.is_empty() { String::new() } else { rem.words.remove(0) };
    match verb.as_str() {
        "add" => rem.add(),
        "list" | "ls" => rem.list(),
        "done" => rem.done(),
        "snooze" => rem.snooze(),
        "disable" => rem.switch(false),
        "enable" => rem.switch(true),
        _ => Err(format!("unknown verb '{verb}'. {USAGE}")),
    }
}

pub fn run(call: &Call) -> Option<Answer> {
    if call.args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Some(said(USAGE));
    }
    Some(answer(call).map_or_else(|why| refused(FAILED, &format!("rem: {why}")), |text| said(&text)))
}

//! The recurring reminders of `.ai/reminders/*.md`, and which of them are due (hooks/lib/reminders.mjs). Dates are UTC days;
//! a malformed file is skipped.

use kit_base::jspath::{self, Style};
use kit_base::{jstext, time};

use crate::config::unquote;
use crate::js::{self, pattern, DOT};
use crate::tickets::frontmatter::frontmatter_block;

/// The days between two rounds of a reminder that names none.
pub const DEFAULT_EVERY: i64 = 7;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reminder {
    pub id: String,
    pub title: String,
    pub every_days: i64,
    pub is_enabled: bool,
    pub last_done: Option<i64>,
    /// As the file has it.
    pub snooze_until: String,
    pub file: String,
}

impl Reminder {
    /// The day the next round is due; `None` when it was never done.
    pub fn due_day(&self) -> Option<i64> {
        Some(self.last_done? + self.every_days)
    }

    pub fn is_snoozed(&self, today: i64) -> bool {
        time::utc_day(&self.snooze_until).is_some_and(|until| today < until)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Due {
    pub id: String,
    pub title: String,
    pub overdue_days: i64,
    pub file: String,
}

#[derive(Clone, Debug, Default)]
pub struct Reminders {
    /// Most overdue first.
    pub due: Vec<Due>,
    pub total: usize,
}

/// `parseInt(text, 10)` when it is above zero.
pub fn positive_int(text: &str) -> Option<i64> {
    let text = jstext::trim(text);
    let text = text.strip_prefix('+').unwrap_or(text);
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|n| *n > 0)
}

/// The names of the reminder files, sorted.
pub fn reminder_files(dir: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let names = entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned());
    let mut names: Vec<String> = names.filter(|name| name.ends_with(".md") && !name.starts_with('_') && name != "README.md").collect();
    names.sort();
    names
}

fn parse(file: String, text: &str) -> Option<Reminder> {
    let fm = Some(frontmatter_block(text)).filter(|fm| !fm.is_empty())?;
    let pick = |key: &str| {
        let re = js::regex(&format!(r"(?m)^{key}:[ \t]*({DOT}*)"));
        re.captures(fm).map_or(String::new(), |c| unquote(jstext::trim(&c[1])).to_string())
    };
    let named = pick("id");
    let id = if named.is_empty() { pattern!(r"^REM-\d+").find(&file)?.as_str().to_string() } else { named };
    Some(Reminder {
        title: Some(pick("title")).filter(|title| !title.is_empty()).unwrap_or_else(|| id.clone()),
        id,
        every_days: positive_int(&pick("every_days")).unwrap_or(DEFAULT_EVERY),
        is_enabled: !pattern!(r"(?i)^(false|no|0)$").is_match(&pick("enabled")),
        last_done: time::utc_day(&pick("last_done")),
        snooze_until: pick("snooze_until"),
        file,
    })
}

/// Every reminder of a folder, by file name.
pub fn read_reminders(dir: &str) -> Vec<Reminder> {
    let read = |file: String| {
        let bytes = std::fs::read(jspath::join(Style::native(), &[dir, &file])).ok()?;
        parse(file, &String::from_utf8_lossy(&bytes))
    };
    reminder_files(dir).into_iter().filter_map(read).collect()
}

pub fn scan_reminders(root: &str, now_ms: i64) -> Reminders {
    let today = now_ms.div_euclid(time::MS_PER_DAY);
    let all = read_reminders(&jspath::join(Style::native(), &[root, ".ai", "reminders"]));
    let total = all.len();
    let is_due = |reminder: &Reminder| reminder.is_enabled && !reminder.is_snoozed(today);
    let due = |reminder: Reminder| {
        let overdue_days = today - reminder.due_day()?;
        (overdue_days >= 0).then_some(Due { id: reminder.id, title: reminder.title, overdue_days, file: reminder.file })
    };
    let mut due: Vec<Due> = all.into_iter().filter(is_due).filter_map(due).collect();
    due.sort_by_key(|due| std::cmp::Reverse(due.overdue_days));
    Reminders { due, total }
}

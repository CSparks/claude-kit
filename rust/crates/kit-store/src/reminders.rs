//! The recurring reminders of `.ai/reminders/*.md` that are due (hooks/lib/reminders.mjs). Dates are UTC days; a
//! malformed file is skipped.

use kit_base::jspath::{self, Style};
use kit_base::{jstext, time};

use crate::config::unquote;
use crate::js::{self, pattern, DOT};

const DEFAULT_EVERY: i64 = 7;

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
fn positive_int(text: &str) -> Option<i64> {
    let text = text.strip_prefix('+').unwrap_or(text);
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|n| *n > 0)
}

pub fn scan_reminders(root: &str, now_ms: i64) -> Reminders {
    let mut out = Reminders::default();
    let dir = jspath::join(Style::native(), &[root, ".ai", "reminders"]);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return out;
    };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    let today = now_ms.div_euclid(time::MS_PER_DAY);
    for file in names {
        if !file.ends_with(".md") || file.starts_with('_') || file == "README.md" {
            continue;
        }
        let Ok(bytes) = std::fs::read(jspath::join(Style::native(), &[&dir, &file])) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let Some(fm) = pattern!(r"^---\n([\s\S]*?)\n---").captures(&text).and_then(|c| c.get(1)).filter(|m| !m.is_empty()) else {
            continue;
        };
        let pick = |key: &str| {
            let re = js::regex(&format!(r"(?m)^{key}:[ \t]*({DOT}*)"));
            re.captures(fm.as_str()).map_or(String::new(), |c| unquote(jstext::trim(&c[1])).to_string())
        };
        let mut id = pick("id");
        if id.is_empty() {
            id = pattern!(r"^REM-\d+").find(&file).map_or(String::new(), |m| m.as_str().to_string());
        }
        if id.is_empty() {
            continue;
        }
        out.total += 1;
        if pattern!(r"(?i)^(false|no|0)$").is_match(&pick("enabled")) {
            continue;
        }
        let Some(last) = time::utc_day(&pick("last_done")) else {
            continue;
        };
        let due = last + positive_int(&pick("every_days")).unwrap_or(DEFAULT_EVERY);
        if today < due || time::utc_day(&pick("snooze_until")).is_some_and(|snooze| today < snooze) {
            continue;
        }
        let title = pick("title");
        let title = if title.is_empty() { id.clone() } else { title };
        out.due.push(Due { id, title, overdue_days: today - due, file });
    }
    out.due.sort_by_key(|d| std::cmp::Reverse(d.overdue_days));
    out
}

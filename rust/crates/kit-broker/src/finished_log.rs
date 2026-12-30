//! The finished-jobs log (scripts/broker/finished-log.mjs), one line for each job that ended.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_shell::js::SPACE_CLASS;
use regex::Regex;

pub const FINISHED_LOG: &str = "finished.log";
const FINISHED_TAIL: usize = 3000;
const NONE: &str = "-";

static LINE: LazyLock<Regex> = LazyLock::new(|| {
    let word = format!("[^{SPACE_CLASS}]+");
    let source = format!(
        r"^({word}) ({word}) ({word}) agent=({word}) ticket=({word})(?: landed=({word}))?(?: limit=([0-9]+) why=([^\n\r\x{{2028}}\x{{2029}}]*))?$"
    );
    Regex::new(&source).expect("fixed pattern")
});

#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub ts: String,
    pub job: String,
    pub verdict: String,
    pub agent: Option<String>,
    pub ticket: Option<String>,
    pub landed: Option<String>,
    /// Set, with `why`, for a run whose limit was raised with a reason.
    pub limit_s: Option<f64>,
    pub why: Option<String>,
}

fn parse(line: &str) -> Option<Finished> {
    let found = LINE.captures(line)?;
    let text = |at: usize| found.get(at).map(|m| m.as_str().to_string());
    let named = |at: usize| text(at).filter(|v| v != NONE);
    let limit_s = found.get(7).and_then(|m| m.as_str().parse().ok());
    Some(Finished {
        ts: text(1)?,
        job: text(2)?,
        verdict: text(3)?,
        agent: named(4),
        ticket: named(5),
        landed: text(6),
        limit_s,
        why: limit_s.and_then(|_| text(8)),
    })
}

impl Finished {
    /// The log's line of it, line end included.
    pub fn line(&self) -> String {
        let or_none = |name: &Option<String>| name.clone().unwrap_or_else(|| NONE.to_string());
        let landed = self.landed.as_ref().map_or_else(String::new, |sha| format!(" landed={sha}"));
        let raised = self.limit_s.zip(self.why.as_ref()).map_or_else(String::new, |(limit, why)| format!(" limit={limit} why={why}"));
        format!("{} {} {} agent={} ticket={}{landed}{raised}\n", self.ts, self.job, self.verdict, or_none(&self.agent), or_none(&self.ticket))
    }
}

/// Adds one line, in one write, so that jobs which end together each leave their own. The line is a signal: a failure to
/// write it is no failure of the job.
pub fn record_finished(broker_dir: &str, finished: &Finished) {
    let file = jspath::join(Style::native(), &[broker_dir, FINISHED_LOG]);
    let _ = std::fs::create_dir_all(broker_dir)
        .and_then(|()| std::fs::OpenOptions::new().append(true).create(true).open(file))
        .and_then(|mut log| std::io::Write::write_all(&mut log, finished.line().as_bytes()));
}

/// The log's tail, oldest first; no log is no entries.
pub fn read_finished(broker_dir: &str) -> Vec<Finished> {
    let file = jspath::join(Style::native(), &[broker_dir, FINISHED_LOG]);
    let Ok(bytes) = std::fs::read(file) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.split('\n').filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(FINISHED_TAIL)..].iter().filter_map(|l| parse(l)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    #[test]
    fn lines_parse_and_dashes_are_absent() {
        let dir = Scratch::new("finished");
        dir.write(
            FINISHED_LOG,
            "2026-01-01T00:00:00.000Z j-1 passed agent=- ticket=-\nhalf writ\n2026-01-01T00:00:01.000Z j-2 landed agent=a1 ticket=T-1 landed=abc limit=900 why=a long build\n",
        );
        let found = read_finished(&dir.root());
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].agent.as_deref(), found[0].landed.as_deref(), found[0].limit_s), (None, None, None));
        assert_eq!(found[1].landed.as_deref(), Some("abc"));
        assert_eq!((found[1].limit_s, found[1].why.as_deref()), (Some(900.0), Some("a long build")));
        assert!(read_finished(&dir.path("none")).is_empty());
        let written = dir.path("made/broker");
        found.iter().for_each(|finished| record_finished(&written, finished));
        assert_eq!(read_finished(&written), found);
    }
}

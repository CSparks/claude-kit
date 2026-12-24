//! Finds a hook that costs or runs too much ([`EXCESS`]) and keeps the reviews of it: one per hook and cause, one notice per
//! review and session. All in memory; it starts nothing and reads no clock.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write;
use std::sync::Arc;

use hook_core::budget::EXCESS;
use hook_core::runs::{SHARED_FACTS, WHOLE_EVENT};
use hook_core::{Event, Run};
use kit_base::iso_time::iso_string;
use serde_json::{json, Value};

const MINUTE_MS: i64 = 60_000;
const MOST_KEPT: usize = 5_000;
const SLOWEST_SHOWN: usize = 3;

/// Who made a call; `agent` is "" for the main thread.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Caller {
    pub session: String,
    pub agent: String,
    pub tool: String,
}

impl Caller {
    pub fn text(&self) -> String {
        let agent = if self.agent.is_empty() { "main thread" } else { &self.agent };
        let tool = if self.tool.is_empty() { "no tool" } else { &self.tool };
        format!("session {}, {agent}, {tool}", self.session)
    }
}

/// One answered event.
pub struct Seen<'a> {
    pub at_ms: i64,
    pub event: Event,
    pub caller: Caller,
    /// The same number for the same event, tool and arguments.
    pub call_key: u64,
    pub runs: &'a [Run],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Slow,
    Starts,
    Runs,
    Loop,
}

impl Cause {
    fn name(self) -> &'static str {
        match self {
            Cause::Slow => "time",
            Cause::Starts => "program-starts",
            Cause::Runs => "runs-per-minute",
            Cause::Loop => "repeated-call",
        }
    }
}

struct Sample {
    at_ms: i64,
    ms: f64,
    starts: u32,
    slow: bool,
    heavy: bool,
    caller: Arc<Caller>,
}

/// The late runs of one hook on one event.
#[derive(Default)]
struct Window {
    runs: VecDeque<Sample>,
    slow: usize,
    heavy: usize,
}

impl Window {
    fn add(&mut self, sample: Sample) {
        let oldest = sample.at_ms - EXCESS.window_ms;
        self.slow += usize::from(sample.slow);
        self.heavy += usize::from(sample.heavy);
        self.runs.push_back(sample);
        while self.runs.len() > MOST_KEPT || self.runs.front().is_some_and(|first| first.at_ms < oldest) {
            let Some(gone) = self.runs.pop_front() else { break };
            self.slow -= usize::from(gone.slow);
            self.heavy -= usize::from(gone.heavy);
        }
    }

    fn last_minute(&self, now_ms: i64) -> usize {
        self.runs.iter().rev().take_while(|run| run.at_ms > now_ms - MINUTE_MS).count()
    }

    fn mostly(&self, over: usize) -> bool {
        over >= EXCESS.over_runs && over * 2 >= self.runs.len()
    }

    /// The minute with the most runs, their count, and who made most of them.
    fn peak(&self) -> Option<(i64, usize, Arc<Caller>)> {
        let mut minutes: HashMap<i64, HashMap<&Arc<Caller>, usize>> = HashMap::new();
        for run in &self.runs {
            *minutes.entry(run.at_ms / MINUTE_MS).or_default().entry(&run.caller).or_default() += 1;
        }
        let (minute, callers) = minutes.into_iter().max_by_key(|(minute, callers)| (callers.values().sum::<usize>(), *minute))?;
        let (driver, _) = callers.iter().max_by_key(|(_, count)| **count)?;
        Some((minute * MINUTE_MS, callers.values().sum(), Arc::clone(driver)))
    }

    fn evidence(&self, hook: &str) -> String {
        let mut text = format!(
            "{hook}: {} runs in the last {} minutes, {} over the time budget, {} over the program budget, {} programs started.",
            self.runs.len(),
            EXCESS.window_ms / MINUTE_MS,
            self.slow,
            self.heavy,
            self.runs.iter().map(|run| run.starts).sum::<u32>()
        );
        if let Some((at_ms, count, driver)) = self.peak() {
            let _ = write!(text, " Peak minute {}: {count} runs, most by {}.", iso_string(at_ms), driver.text());
        }
        let mut slowest: Vec<&Sample> = self.runs.iter().collect();
        slowest.sort_by(|a, b| b.ms.total_cmp(&a.ms));
        let shown: Vec<String> =
            slowest.iter().take(SLOWEST_SHOWN).map(|run| format!("{:.0} ms at {} ({})", run.ms, iso_string(run.at_ms), run.caller.text())).collect();
        let _ = write!(text, " Slowest: {}.", shown.join("; "));
        text
    }
}

struct Review {
    number: usize,
    cause: Cause,
    hooks: Vec<&'static str>,
    opened_ms: i64,
    what: String,
    /// The filed ticket: `None` while it is being filed, "" when nothing could be filed.
    ticket: Option<String>,
    /// Excesses this review covered after it was opened.
    more: usize,
    owed: HashSet<String>,
    told: HashSet<String>,
}

/// One ticket to file; its id goes to [`Excesses::filed`].
#[derive(Clone, Debug, PartialEq)]
pub struct Filing {
    pub review: usize,
    pub ticket: Value,
}

#[derive(Default)]
pub struct Excesses {
    windows: HashMap<(Event, &'static str), Window>,
    same: HashMap<(String, String, u64), VecDeque<i64>>,
    live: HashMap<(String, String), i64>,
    reviews: Vec<Review>,
    opened: usize,
}

struct Found {
    cause: Cause,
    hooks: Vec<&'static str>,
    what: String,
}

impl Excesses {
    /// Takes one event in and gives the tickets to file for what it confirmed.
    pub fn see(&mut self, seen: &Seen) -> Vec<Filing> {
        let runs: Vec<&Run> = seen.runs.iter().filter(|run| run.hook != WHOLE_EVENT && run.hook != SHARED_FACTS).collect();
        if runs.is_empty() || seen.caller.session.is_empty() {
            return Vec::new();
        }
        let who = (seen.caller.session.clone(), seen.caller.agent.clone());
        self.live.insert(who, seen.at_ms);
        self.live.retain(|_, last| *last >= seen.at_ms - EXCESS.window_ms);
        self.reviews.retain(|review| review.opened_ms >= seen.at_ms - EXCESS.reviewed_ms);
        let found: Vec<Found> = self.over_limits(seen, &runs).into_iter().chain(self.repeated(seen, &runs)).collect();
        found.into_iter().filter_map(|found| self.review(found, seen)).collect()
    }

    fn over_limits(&mut self, seen: &Seen, runs: &[&Run]) -> Vec<Found> {
        let caller = Arc::new(seen.caller.clone());
        let most = EXCESS.runs_per_minute + EXCESS.runs_per_agent * self.live.len();
        let (mut slow, mut hammered, mut found) = (Vec::new(), Vec::new(), Vec::new());
        for run in runs {
            let window = self.windows.entry((seen.event, run.hook)).or_default();
            let (is_slow, heavy) = (run.budget.is_slow(run.ms), run.starts > run.budget.starts);
            window.add(Sample { at_ms: seen.at_ms, ms: run.ms, starts: run.starts, slow: is_slow, heavy, caller: Arc::clone(&caller) });
            if is_slow && window.mostly(window.slow) {
                slow.push(run.hook);
            }
            if heavy && window.mostly(window.heavy) {
                let what = format!("{} of its last {} runs started more programs than its budget of {}", window.heavy, window.runs.len(), run.budget.starts);
                found.push(Found { cause: Cause::Starts, hooks: vec![run.hook], what });
            }
            if window.last_minute(seen.at_ms) > most {
                hammered.push(run.hook);
            }
        }
        if !slow.is_empty() {
            let what = format!("at least {} runs in {} minutes, and half of all, passed the time budget", EXCESS.over_runs, EXCESS.window_ms / MINUTE_MS);
            found.push(Found { cause: Cause::Slow, hooks: slow, what });
        }
        if !hammered.is_empty() {
            let what = format!("more than {most} runs in one minute, the limit for {} live agents", self.live.len());
            found.push(Found { cause: Cause::Runs, hooks: hammered, what });
        }
        found
    }

    fn repeated(&mut self, seen: &Seen, runs: &[&Run]) -> Option<Found> {
        let since = seen.at_ms - MINUTE_MS;
        self.same.retain(|_, times| times.back().is_some_and(|last| *last > since));
        let times = self.same.entry((seen.caller.session.clone(), seen.caller.agent.clone(), seen.call_key)).or_default();
        times.push_back(seen.at_ms);
        while times.len() > MOST_KEPT || times.front().is_some_and(|first| *first <= since) {
            times.pop_front();
        }
        (times.len() >= EXCESS.same_call).then(|| Found {
            cause: Cause::Loop,
            hooks: runs.iter().map(|run| run.hook).collect(),
            what: format!("the same call came {} times in one minute from {}, the limit is {}", times.len(), seen.caller.text(), EXCESS.same_call),
        })
    }

    /// Adds what was found to the open review that covers it, or opens one and gives its ticket.
    fn review(&mut self, mut found: Found, seen: &Seen) -> Option<Filing> {
        let covers = |review: &Review, hook: &&'static str| review.cause == found.cause && review.hooks.contains(hook);
        let known = self.reviews.iter().position(|review| found.hooks.iter().any(|hook| covers(review, hook)));
        found.hooks.retain(|hook| !self.reviews.iter().any(|review| covers(review, hook)));
        let joins = |review: &Review| review.cause == found.cause && found.cause != Cause::Starts && seen.at_ms - review.opened_ms < EXCESS.joins_ms;
        let home = if found.hooks.is_empty() { known } else { self.reviews.iter().position(joins) };
        if let Some(review) = home.map(|at| &mut self.reviews[at]) {
            review.more += 1;
            review.hooks.append(&mut found.hooks);
            // Whoever loops is told; a slow or crowded hook is one review for all.
            if found.cause == Cause::Loop && !review.told.contains(&seen.caller.session) {
                review.owed.insert(seen.caller.session.clone());
            }
            return None;
        }
        self.opened += 1;
        let driver = self.driver(&found, seen);
        let ticket = self.ticket(&found, seen, &driver);
        self.reviews.push(Review {
            number: self.opened,
            cause: found.cause,
            hooks: found.hooks,
            opened_ms: seen.at_ms,
            what: found.what,
            ticket: None,
            more: 0,
            owed: HashSet::from([driver.session]),
            told: HashSet::new(),
        });
        Some(Filing { review: self.opened, ticket })
    }

    fn window(&self, seen: &Seen, hook: &'static str) -> Option<&Window> {
        self.windows.get(&(seen.event, hook))
    }

    fn driver(&self, found: &Found, seen: &Seen) -> Caller {
        let peak = || self.window(seen, found.hooks.first()?)?.peak();
        match found.cause {
            Cause::Loop => seen.caller.clone(),
            _ => peak().map_or_else(|| seen.caller.clone(), |(_, _, driver)| (*driver).clone()),
        }
    }

    /// The arguments of the kit's filer; a bug has high priority there, and one `shape` has one open ticket.
    fn ticket(&self, found: &Found, seen: &Seen, driver: &Caller) -> Value {
        let first = found.hooks[0];
        let others = if found.hooks.len() > 1 { format!(" and {} more", found.hooks.len() - 1) } else { String::new() };
        let evidence: Vec<String> = found.hooks.iter().filter_map(|hook| Some(self.window(seen, hook)?.evidence(hook))).collect();
        json!({
            "shape": format!("hook-excess:{}:{first}", found.cause.name()),
            "title": format!("hook {first}{others} in excess on {} ({}): {}", seen.event, found.cause.name(), found.what),
            "detail": format!(
                "Review the cause at once: what drives the runs, or what makes them slow, and remove it.\n\nLimit passed ({}): {}.\nDriven by: {}.\nEvery hook's times: hook-service --times\n\n{}",
                found.cause.name(),
                found.what,
                driver.text(),
                evidence.join("\n\n")
            ),
        })
    }

    pub fn filed(&mut self, review: usize, id: &str) {
        if let Some(review) = self.reviews.iter_mut().find(|one| one.number == review) {
            review.ticket = Some(id.to_string());
        }
    }

    /// What the session's main thread has to be told, each review once.
    pub fn take_notices(&mut self, session: &str) -> Vec<String> {
        let mut notices = Vec::new();
        for review in &mut self.reviews {
            let Some(id) = &review.ticket else { continue };
            if !review.owed.remove(session) {
                continue;
            }
            review.told.insert(session.to_string());
            let filed = if id.is_empty() { "Nothing could be filed: file a kit bug with this text".to_string() } else { format!("Filed as {id}") };
            let again = if review.more > 0 { format!(" It was passed {} more times since.", review.more) } else { String::new() };
            notices.push(format!(
                "HOOK EXCESS ({}): {}: {}.{again} {filed}. Dispatch a review agent for it now: it finds the cause and removes it.",
                review.cause.name(),
                review.hooks.join(", "),
                review.what
            ));
        }
        notices
    }
}

#[cfg(test)]
#[path = "excess_tests.rs"]
mod tests;

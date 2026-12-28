//! The reconciler for worker work left open when a worker ends (hooks/lib/handback.mjs). From the roster, the broker's
//! files and the ticket Notes it names what is open per ended writer. Every item is a notice: nothing here dispatches,
//! reopens or resumes.

mod describe;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_broker::finished_log::{read_finished, Finished};
use kit_broker::red_run::ticket_notes;
use kit_broker::slots::finished_ack::{ack_jobs, agent_key, read_acks};
use kit_broker::slots::iso_time::date_parse;
use kit_broker::slots::submissions::{read_submissions, submitted_job};
use kit_store::dispatch::agent_context::{handoff_count, has_handoff, waste_flag};
use kit_store::dispatch::context_breakdown::Collapse;
use kit_store::dispatch::dispatch_context::tickets_cited;
use kit_store::dispatch::Row;
use kit_store::questions::handback_seen::{resumed_and_live, seen_by_agent};
use kit_store::subagent_transcript::{claude_home, is_live};
use kit_store::tickets::dispatch_ladder::Ladder;
use serde_json::{json, Value};

use crate::handback_landed::{landed_on_main, resumable};
use crate::handback_queued::apply_queued;
use crate::reopened::{reopen_state, resume_covers, Reopen};
use crate::successor::{
    cites, dispatched_tickets, field, first_seen, handoff_closed, is_closed, open_ticket_status, owning, prime_tickets, recent, retired_at, succeeded, ticket_text,
};
use crate::Host;

const ENDED: [&str; 4] = ["done", "error", "killed", "stale"];
const ABNORMAL: [&str; 3] = ["error", "killed", "stale"];
const LOST_GRACE_MS: i64 = 2 * 60 * 1000;
const ID_PREFIX_UNITS: usize = 8;
const LANDED: &str = "landed";
const AUTO_ACK: &str = "auto:landed-on-main";

pub struct Options<'a> {
    pub host: Host<'a>,
    pub now_ms: i64,
    /// The asking session, "" when none.
    pub session_id: &'a str,
    /// Acknowledge a finished job whose commit is on main and in its ticket.
    pub auto_ack: bool,
    pub collapse: Collapse<'a>,
    pub ladder: Option<&'a Ladder>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub kind: &'static str,
    pub key: String,
    pub step: &'static str,
    pub agent: String,
    pub scope: Option<String>,
    pub ticket: Option<String>,
    pub job: Option<String>,
    pub verdict: Option<String>,
    pub landed: Option<String>,
    pub purged: bool,
    pub text: String,
    pub retired: String,
}

/// `<root>/target/broker`.
pub fn broker_dir(root: &str) -> String {
    jspath::join(Style::native(), &[root, "target", "broker"])
}

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

fn lanes(dir: &str) -> Vec<String> {
    let lanes_dir = join(&[dir, "lanes"]);
    let mut found = vec![dir.to_string()];
    if let Ok(entries) = std::fs::read_dir(&lanes_dir) {
        found.extend(entries.flatten().map(|e| join(&[&lanes_dir, &e.file_name().to_string_lossy()])));
    }
    found
}

/// What one pass reads once.
struct Pass<'a> {
    root: &'a str,
    dir: String,
    rows: &'a [Row],
    options: &'a Options<'a>,
    lanes: Vec<String>,
    finished: Vec<Finished>,
    ledger: Vec<Value>,
    acks: HashSet<String>,
    by_job: HashMap<String, String>,
    live_tickets: HashSet<String>,
    /// Ledger and finished-line positions by agent: matching each row against every line is the whole pass's time.
    submitted_by: ByAgent,
    ran_by: ByAgent,
}

type ByAgent = HashMap<Vec<u16>, Vec<usize>>;

fn by_agent<'a>(agents: impl Iterator<Item = &'a str>) -> ByAgent {
    let mut grouped = ByAgent::new();
    for (at, agent) in agents.enumerate() {
        if let Some(key) = agent_key(agent) {
            grouped.entry(key).or_default().push(at);
        }
    }
    grouped
}

struct Job {
    id: String,
    ticket: Option<String>,
    submitted_at: Option<String>,
    finished: Option<Finished>,
}

impl Job {
    /// The shape `seen_by_agent` reads.
    fn as_value(&self) -> Value {
        json!({ "id": self.id, "submittedAt": self.submitted_at, "fin": { "ts": self.finished.as_ref().map(|f| f.ts.as_str()) } })
    }
}

fn given(value: Option<&str>) -> Option<String> {
    value.filter(|v| !v.is_empty()).map(str::to_string)
}

fn member(row: &Value, key: &str) -> Option<String> {
    given(row.get(key).and_then(Value::as_str))
}

fn put(jobs: &mut Vec<Job>, job: Job) {
    match jobs.iter_mut().find(|j| j.id == job.id) {
        Some(held) => *held = job,
        None => jobs.push(job),
    }
}

impl Pass<'_> {
    fn in_lane(&self, sub: &str, job: &str) -> bool {
        self.lanes.iter().any(|lane| Path::new(&join(&[lane, sub, &format!("{job}.json")])).exists())
    }

    fn waits(&self, job: &str) -> bool {
        self.in_lane("queue", job) || self.in_lane("results", job)
    }

    /// The agent that submitted a finished job: the finished line's own tag, else the submission ledger's.
    fn agent_of<'f>(&'f self, finished: &'f Finished) -> Option<&'f str> {
        finished.agent.as_deref().filter(|a| !a.is_empty()).or_else(|| self.by_job.get(&finished.job).map(String::as_str).filter(|a| !a.is_empty()))
    }

    /// A finished line with no agent and no ledger row belongs to the latest work-owning row citing its ticket that
    /// started before the job finished.
    fn untagged_claims(&self) -> HashMap<String, Vec<&Finished>> {
        let mut claims: HashMap<String, Vec<&Finished>> = HashMap::new();
        for finished in &self.finished {
            let Some(ticket) = finished.ticket.as_deref().filter(|t| !t.is_empty()) else { continue };
            if self.agent_of(finished).is_some() || self.by_job.contains_key(&finished.job) {
                continue;
            }
            let mut owner: Option<&Row> = None;
            for row in self.rows {
                let older = cites(row, ticket) && !jstext::cmp_utf16(&first_seen(row), &finished.ts).is_gt();
                if older && owner.is_none_or(|held| jstext::cmp_utf16(field(row, "firstSeen"), field(held, "firstSeen")).is_gt()) && owning(self.root, row, self.options.host) {
                    owner = Some(row);
                }
            }
            if let Some(owner) = owner {
                claims.entry(field(owner, "id").to_string()).or_default().push(finished);
            }
        }
        claims
    }

    fn jobs_of(&self, row: &Row, claimed: &[&Finished]) -> Vec<Job> {
        let id = field(row, "id");
        let mut jobs: Vec<Job> = Vec::new();
        for &finished in claimed {
            put(&mut jobs, Job { id: finished.job.clone(), ticket: finished.ticket.clone(), submitted_at: None, finished: Some(finished.clone()) });
        }
        let Some(key) = agent_key(id) else { return jobs };
        let lines = |index: &'_ ByAgent| index.get(&key).cloned().unwrap_or_default();
        for entry in lines(&self.submitted_by).into_iter().map(|at| &self.ledger[at]) {
            let Some(job) = member(entry, "id") else { continue };
            put(&mut jobs, Job { id: job, ticket: member(entry, "ticket"), submitted_at: member(entry, "submittedAt"), finished: None });
        }
        for finished in lines(&self.ran_by).into_iter().map(|at| &self.finished[at]) {
            let held = jobs.iter().find(|j| j.id == finished.job);
            let ticket = held.and_then(|j| j.ticket.clone()).filter(|t| !t.is_empty()).or_else(|| finished.ticket.clone());
            let submitted_at = held.and_then(|j| j.submitted_at.clone());
            put(&mut jobs, Job { id: finished.job.clone(), ticket, submitted_at, finished: Some(finished.clone()) });
        }
        jobs
    }

    fn open_ticket(&self, ticket: &str) -> Result<bool, String> {
        Ok(open_ticket_status(self.options.host.env, self.root, ticket)?.is_some_and(|status| !is_closed(&status)))
    }

    fn succeeded(&self, row: &Row, ticket: &str, since: &str) -> bool {
        succeeded(self.root, self.rows, row, ticket, since, self.options.host)
    }

    fn base(&self, row: &Row) -> Item {
        Item { agent: field(row, "id").to_string(), scope: given(Some(field(row, "scope"))), ..Item::default() }
    }

    fn job_item(&self, row: &Row, job: &Job, jobs: &[Value]) -> Result<Option<Item>, String> {
        let since = match &job.finished {
            Some(finished) => finished.ts.clone(),
            None => job.submitted_at.clone().unwrap_or_else(|| retired_at(row)),
        };
        if self.acks.contains(&job.id) {
            return Ok(None);
        }
        let ticket = job.ticket.as_deref().filter(|t| !t.is_empty());
        if let Some(ticket) = ticket {
            if !self.open_ticket(ticket)? || self.succeeded(row, ticket, &since) {
                return Ok(None);
            }
        }
        let base = Item { ticket: ticket.map(str::to_string), job: Some(job.id.clone()), ..self.base(row) };
        let env = self.options.host.env;
        if let Some(finished) = &job.finished {
            let unread = ABNORMAL.contains(&field(row, "status")) || jstext::cmp_utf16(&finished.ts, &retired_at(row)).is_gt();
            if !unread || env.timed("handbacks.seen", || seen_by_agent(&self.dir, &Value::Object(row.clone()), &job.as_value(), jobs, env)) {
                return Ok(None);
            }
            if finished.verdict == LANDED && self.options.auto_ack && env.timed("handbacks.landed", || landed_on_main(self.root, ticket.unwrap_or(""), finished.landed.as_deref().unwrap_or(""), env))? {
                ack_jobs(&self.dir, &[&job.id], AUTO_ACK, self.options.now_ms).map_err(|error| format!("the ack of {}: {error}", job.id))?;
                return Ok(None);
            }
            // Reopening needs a transcript SendMessage can reach.
            let step = if env.timed("handbacks.resumable", || resumable(row, self.options.session_id, env) && waste_flag(row, env, self.options.collapse).is_empty()) {
                "reopen"
            } else if finished.verdict == LANDED && finished.landed.as_deref().is_some_and(|l| !l.is_empty()) {
                "ack"
            } else {
                "fresh-worker"
            };
            return Ok(Some(Item {
                kind: "result-ready",
                step,
                key: format!("result-ready:{}", job.id),
                verdict: Some(finished.verdict.clone()),
                landed: given(finished.landed.as_deref()),
                purged: !self.in_lane("results", &job.id),
                ..base
            }));
        }
        if self.waits(&job.id) {
            return Ok(None);
        }
        if job.submitted_at.as_deref().and_then(date_parse).is_some_and(|at| self.options.now_ms - at < LOST_GRACE_MS) {
            return Ok(None);
        }
        let step = if submitted_job(&self.dir, &job.id).is_some() {
            "resubmit"
        } else if ticket.is_some() {
            "fresh-worker"
        } else {
            "unrecoverable"
        };
        Ok(Some(Item { kind: "job-lost", step, key: format!("job-lost:{}", job.id), ..base }))
    }

    /// A brief citing several tickets with no task label owns those whose ticket text names the agent, else all of them.
    fn owned_tickets(&self, row: &Row) -> Result<Vec<String>, String> {
        let cited = dispatched_tickets(row);
        let labelled = tickets_cited(field(row, "task")).iter().any(|t| cited.contains(t));
        if labelled || cited.len() < 2 {
            return Ok(cited);
        }
        let prefix = String::from_utf16_lossy(&field(row, "id").encode_utf16().take(ID_PREFIX_UNITS).collect::<Vec<_>>());
        let mut touched = Vec::new();
        for ticket in &cited {
            if ticket_text(self.options.host.env, self.root, ticket)?.unwrap_or_default().contains(&prefix) {
                touched.push(ticket.clone());
            }
        }
        Ok(if touched.is_empty() { cited } else { touched })
    }

    fn work_items(&self, row: &Row) -> Result<Vec<Item>, String> {
        let mut found = Vec::new();
        let id = field(row, "id");
        let abnormal = ABNORMAL.contains(&field(row, "status"));
        let env = self.options.host.env;
        for ticket in env.timed("handbacks.owned", || self.owned_tickets(row))? {
            if self.live_tickets.contains(&ticket)
                || !self.open_ticket(&ticket)?
                || self.succeeded(row, &ticket, &retired_at(row))
                || env.timed("handbacks.closed", || handoff_closed(env, self.root, &ticket, id))?
            {
                continue;
            }
            let notes = ticket_notes(self.options.host.env, self.root, &ticket)?.unwrap_or_default();
            let handoff = has_handoff(&notes, id);
            let reopened = if handoff || abnormal { reopen_state(self.root, row, &ticket, self.options.now_ms, &retired_at(row)) } else { None };
            let (kind, step, key) = match reopened {
                Some(Reopen::Active) => continue,
                Some(Reopen::Silent) => ("reopened", "reopened-silent", format!("reopened:{id}:{ticket}")),
                None if handoff && resume_covers(self.root, row, &ticket, handoff_count(&notes, id)) => continue,
                None if handoff => ("successor", "successor", format!("successor:{id}:{ticket}")),
                None if abnormal => ("dead", "fresh-worker", format!("dead:{id}:{ticket}")),
                None => continue,
            };
            found.push(Item { kind, step, key, ticket: Some(ticket), ..self.base(row) });
        }
        Ok(found)
    }

    fn still_working(&self, row: &Row) -> bool {
        let (env, now_ms) = (self.options.host.env, self.options.now_ms);
        let value = Value::Object(row.clone());
        env.timed("handbacks.live", || (field(row, "status") == "stale" && is_live(&value, now_ms, &claude_home(env))) || resumed_and_live(&value, now_ms, env))
    }

    /// An agent still working owes nothing. Asking costs file lookups, so it is asked only of a row with a run to
    /// judge or something to say.
    fn row_items(&self, row: &Row, claimed: &[&Finished]) -> Result<Vec<Item>, String> {
        let jobs = self.jobs_of(row, claimed);
        let unjudged = jobs.iter().any(|j| !self.acks.contains(&j.id));
        if unjudged && self.still_working(row) {
            return Ok(Vec::new());
        }
        let waiting = jobs.iter().any(|j| j.finished.is_none() && self.waits(&j.id));
        let values: Vec<Value> = jobs.iter().map(Job::as_value).collect();
        let mut found = Vec::new();
        for job in &jobs {
            found.extend(self.job_item(row, job, &values)?);
        }
        if found.is_empty() && !waiting {
            found = self.options.host.env.timed("handbacks.tickets", || self.work_items(row))?;
        }
        if !unjudged && !found.is_empty() && self.still_working(row) {
            return Ok(Vec::new());
        }
        let retired = retired_at(row);
        Ok(found.into_iter().map(|item| Item { text: describe::describe(&item, row, self.options), retired: retired.clone(), ..item }).collect())
    }
}

/// One open-work item per ticket and kind: a ticket's earlier retired agents are superseded by its latest.
fn latest_per_ticket(items: Vec<Item>) -> Vec<Item> {
    let mut keep: Vec<(String, Item)> = Vec::new();
    for item in items {
        let per_ticket = item.kind == "successor" || item.kind == "dead";
        let slot = if per_ticket { format!("{}:{}", item.kind, item.ticket.as_deref().unwrap_or("")) } else { item.key.clone() };
        match keep.iter_mut().find(|(held, _)| *held == slot) {
            Some((_, held)) => {
                if !per_ticket || jstext::cmp_utf16(&item.retired, &held.retired).is_gt() {
                    *held = item;
                }
            }
            None => keep.push((slot, item)),
        }
    }
    keep.into_iter().map(|(_, item)| item).collect()
}

/// Tickets with a submitted job still queued or running, whoever submitted it.
fn live_tickets(pass: &Pass) -> HashSet<String> {
    let done: HashSet<&str> = pass.finished.iter().map(|f| f.job.as_str()).collect();
    pass.ledger
        .iter()
        .filter_map(|entry| Some((member(entry, "ticket")?, member(entry, "id")?)))
        .filter(|(_, id)| !done.contains(id.as_str()) && pass.waits(id))
        .map(|(ticket, _)| ticket)
        .collect()
}

pub fn reconcile_handbacks(root: &str, rows: &[Row], options: &Options) -> Result<Vec<Item>, String> {
    let dir = broker_dir(root);
    let env = options.host.env;
    let (ledger, queued, finished, acks) = env.timed("handbacks.reads", || (read_submissions(&dir), lanes(&dir), read_finished(&dir), read_acks(&dir)));
    let by_job = ledger.iter().filter_map(|s| Some((member(s, "id")?, member(s, "agent").unwrap_or_default()))).collect();
    let mut pass = Pass {
        root,
        rows,
        options,
        lanes: queued,
        finished,
        acks,
        ledger,
        by_job,
        live_tickets: HashSet::new(),
        submitted_by: ByAgent::new(),
        ran_by: ByAgent::new(),
        dir,
    };
    let judged = |row: &&Row| ENDED.contains(&field(row, "status")) && recent(row, options.now_ms);
    let cited: Vec<String> = rows.iter().filter(judged).flat_map(dispatched_tickets).collect();
    prime_tickets(env, root, &cited.iter().map(String::as_str).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>());
    pass.live_tickets = live_tickets(&pass);
    pass.submitted_by = by_agent(pass.ledger.iter().map(|s| s.get("agent").and_then(Value::as_str).unwrap_or("")));
    pass.ran_by = by_agent(pass.finished.iter().map(|f| pass.agent_of(f).unwrap_or("")));
    let claims = pass.untagged_claims();
    let mut items = Vec::new();
    for row in rows {
        if !ENDED.contains(&field(row, "status")) || !recent(row, options.now_ms) || !env.timed("handbacks.owning", || owning(root, row, options.host)) {
            continue;
        }
        items.extend(pass.row_items(row, claims.get(field(row, "id")).map_or(&[], Vec::as_slice))?);
    }
    Ok(apply_queued(root, rows, latest_per_ticket(items)))
}

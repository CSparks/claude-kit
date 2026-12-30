//! The command line: what was asked, whether it may run, and what it prints.

use kit_base::jspath::realpath;
use kit_base::published_link::current_sha;
use kit_base::runtime_path::runtime_root;
use kit_broker::builds::run_end;
use kit_store::command::{Answer, Call, FAILED};

use crate::back::{lead_to, lists, way_back};
use crate::children::git;
use crate::places::{current, join};
use crate::prune::Pruning;
use crate::seal::{Sealing, UNCHANGED};
use crate::{drift, followup, holders, lock, page, service};

/// How every line for the reader begins, the ones of scripts/runtime-publish.mjs too.
const NAME: &str = "runtime-publish";
const PUBLISH_SCRIPT: (&str, &str) = ("publish:runtime", "exports the committed HEAD and moves `current`");
const BACK_SCRIPT: (&str, &str) = ("publish:back", "returns `current` to the copy it left");
const BUILD_TARGET: &str = "cargo-target";
const DEFAULT_KEEP: usize = 3;
const GRACE_MS: i64 = 72 * 60 * 60 * 1000;

struct Asked<'a> {
    call: &'a Call,
    runtime: String,
}

impl<'a> Asked<'a> {
    fn of(call: &'a Call) -> Asked<'a> {
        let named = value(call, "--runtime").map_or_else(|| runtime_root(&call.env), str::to_string);
        Asked { call, runtime: call.resolve(&named) }
    }

    /// The checkout whose HEAD is meant.
    fn repo(&self) -> Result<String, String> {
        value(self.call, "--repo").map(|repo| self.call.resolve(repo)).ok_or_else(|| "name the checkout with --repo <folder>".to_string())
    }

    /// Has the machine's service go over to the copy `current` names. It serves its own runtime folder, never another one.
    fn tell_service(&self, out: &mut Answer) {
        let own = self.call.resolve(&runtime_root(&self.call.env));
        if self.runtime == own || realpath(&self.runtime).is_some_and(|real| Some(real) == realpath(&own)) {
            // The service outlives this run and has no part in its end.
            let mut env = self.call.env.clone();
            env.remove(run_end::NOTE_ENV);
            report(service::tell(&current(&self.runtime), &self.call.cwd, &env), out);
        }
    }

    fn publish(&self, out: &mut Answer) -> Result<(), String> {
        let (call, runtime, repo) = (self.call, self.runtime.as_str(), self.repo()?);
        let check = drift::check(&repo, drift::installed(&call.env).as_ref(), &call.env);
        note(out, &check.warn);
        if !check.refuse.is_empty() {
            return Err(format!("refusing to publish; `current` is unchanged.\n  - {}", check.refuse.join("\n  - ")));
        }
        call.tell(out);
        let held = lock::take(runtime, call)?;
        let named = |args: &[&str]| git(&repo, args, &call.env).map(|out| out.trim().to_string());
        let commit = named(&["rev-parse", "HEAD"])?;
        let sha = named(&["rev-parse", "--short", &commit])?;
        let target = join(&[runtime, BUILD_TARGET]);
        let mut notes = Vec::new();
        let build = |programs: &crate::programs::Programs, tree: &str| programs.build(tree, &target, &call.cwd, &call.env);
        let build_page = |tree: &str| page::build(runtime, tree, &target, &call.cwd, &call.env);
        let sealed = Sealing { repo: &repo, runtime, commit: &commit, sha: &sha, env: &call.env, build: &build, build_page: &build_page }.seal(&mut notes);
        note(out, &notes);
        sealed?;
        run_end::still_wanted(&call.env).map_err(unwanted)?;
        let keep = value(call, "--keep").and_then(|keep| keep.parse().ok()).filter(|keep| *keep > 0).unwrap_or(DEFAULT_KEEP);
        note(out, &Pruning { runtime, next: &sha, keep, grace_ms: GRACE_MS, now_ms: call.now_ms, env: &call.env, running: &holders::running }.prune());
        let leads = current(runtime);
        self.go_live(held, &sha, &format!("runtime: {sha} -> {leads}\nrun kit scripts from {leads}/scripts/ (q.mjs, t.mjs, cap.mjs)\n"), out)
    }

    /// Goes back without a checkout too: it is the way out when nothing else works.
    fn back(&self, out: &mut Answer) -> Result<(), String> {
        let held = lock::take(&self.runtime, self.call)?;
        let repo = self.repo().ok();
        let lists = lists(&self.runtime, repo.as_deref());
        if repo.is_none() {
            let read = if lists.is_empty() { "none, the published copies hold no list".to_string() } else { lists.join(" and ") };
            note(out, &[format!("no checkout is named; the list of faulty copies used: {read}")]);
        }
        let sha = way_back(&self.runtime, &lists)?;
        self.go_live(held, &sha, &format!("runtime: back to {sha} -> {}\n", current(&self.runtime)), out)
    }

    /// Moves `current` to the copy `sha`, unless this run was asked to end first, and has the service follow. Nobody ends the
    /// run between the two.
    fn go_live(&self, held: lock::Held, sha: &str, said: &str, out: &mut Answer) -> Result<(), String> {
        let _committed = run_end::commit(&self.call.env).map_err(unwanted)?;
        lead_to(&self.runtime, sha)?;
        drop(held);
        out.stdout += said;
        self.call.tell(out);
        self.tell_service(out);
        match current_sha(&self.runtime) {
            leads if leads == sha => out.stdout += &format!("LIVE: `current` leads to {sha}\n"),
            _ => return Err(format!("`current` was moved to {sha} and another program moved it since")),
        }
        Ok(())
    }
}

fn unwanted(why: String) -> String {
    format!("{UNCHANGED}: {why}")
}

fn is_named(call: &Call, flag: &str) -> bool {
    call.args.iter().any(|arg| arg == flag)
}

/// The word after `flag`.
fn value<'a>(call: &'a Call, flag: &str) -> Option<&'a str> {
    let at = call.args.iter().position(|arg| arg == flag)?;
    call.args.get(at + 1).map(String::as_str).filter(|word| !word.is_empty())
}

fn note(out: &mut Answer, notes: &[String]) {
    out.stderr.extend(notes.iter().map(|line| format!("{NAME}: {line}\n")));
}

/// Prints what a restart of the service came to; a refusal fails the command.
fn report((is_ok, said): (bool, String), out: &mut Answer) {
    if !said.is_empty() {
        let to = if is_ok { &mut out.stdout } else { &mut out.stderr };
        *to += &format!("{said}\n");
    }
    if !is_ok {
        out.code = FAILED;
    }
}

fn refuse(out: &mut Answer, why: &str) {
    note(out, &[why.to_string()]);
    out.code = FAILED;
}

pub fn run(call: &Call) -> Option<Answer> {
    let mut out = Answer::default();
    let asked = Asked::of(call);
    if is_named(call, "--restart-service") {
        report(service::restart(&current(&call.resolve(&runtime_root(&call.env))), &call.cwd, &call.env), &mut out);
        return Some(out);
    }
    if is_named(call, "--followup") {
        let reference = value(call, "--followup").filter(|reference| !reference.starts_with("--"));
        match asked.repo().and_then(|repo| followup::run(call, &repo, &asked.runtime, reference)) {
            Ok(answer) => out = answer,
            Err(why) => refuse(&mut out, &why),
        }
        return Some(out);
    }
    let goes_back = is_named(call, "--back");
    let (script, does) = if goes_back { BACK_SCRIPT } else { PUBLISH_SCRIPT };
    if call.env.get("npm_lifecycle_event") != Some(script) {
        refuse(&mut out, &format!("refusing - run `npm run {script}`, which {does}."));
        return Some(out);
    }
    let done = if goes_back { asked.back(&mut out) } else { asked.publish(&mut out) };
    if let Err(why) = done {
        refuse(&mut out, &why);
        let leads = current_sha(&asked.runtime);
        out.stderr += &format!("NOT LIVE: `current` leads to {}\n", if leads.is_empty() { "no copy" } else { &leads });
    }
    Some(out)
}

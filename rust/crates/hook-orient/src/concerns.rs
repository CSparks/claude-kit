//! Jobs a game does itself though its framework owns them (scripts/concern-check.mjs). The answer needs the code index,
//! which only the JavaScript reads, so the script runs as a background fact, and only for a project with a framework.

use std::path::Path;

use kit_background_facts::{Kind, Run};
use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Program};
use kit_store::frameworks::frameworks::frameworks_for;

use crate::facts::{barred, lines_of, pending};
use crate::Ctx;

const CONCERNS: Kind = Kind { name: "orient-concerns", stale_after_ms: 30 * 60_000, limit_ms: 60_000 };
const TITLE: &str = "FRAMEWORK OWNS THIS";
const SCRIPT: &str = "const { pathToFileURL } = await import('node:url');
const { concernBlock } = await import(pathToFileURL(process.argv[1]).href);
process.stdout.write(JSON.stringify(await concernBlock(process.argv[2])));";

fn found(run: &Run, kit_root: &str) -> Option<Vec<String>> {
    // The working-tree section names what is not read.
    if !barred(run, kit_root).is_empty() {
        return Some(Vec::new());
    }
    let script = jspath::join(Style::native(), &[kit_root, "scripts", "concern-check.mjs"]);
    let args = ["--input-type=module", "-e", SCRIPT, &script, &run.repo];
    let ran = run_program(&Program { program: "node", args: &args, cwd: &run.repo, env: &run.env, stdin: None, limit_ms: Some(run.left_ms()) });
    ran.succeeded().then(|| serde_json::from_slice(&ran.stdout).ok()).flatten()
}

pub fn section(ctx: &mut Ctx) {
    let kit_root = ctx.call.kit_root.clone();
    let contracts = jspath::join(Style::native(), &[&kit_root, "frameworks"]);
    let checked_out = |name: &str| !name.is_empty() && Path::new(&ctx.root).join(name).exists();
    if !frameworks_for(&ctx.root, &contracts).iter().any(|f| f.submodule.as_deref().is_some_and(checked_out)) {
        return;
    }
    match lines_of(ctx, &CONCERNS, &ctx.root, TITLE, move |run| found(run, &kit_root)) {
        None => ctx.out.push(pending(TITLE)),
        Some((lines, checked)) => {
            let Some((header, rows)) = lines.split_first() else { return };
            ctx.out.push(format!("{} ({checked}) ---", header.trim_end_matches(" ---")));
            ctx.out.extend(rows.iter().cloned());
            ctx.out.push(String::new());
        }
    }
}

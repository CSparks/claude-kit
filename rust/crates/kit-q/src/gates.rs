//! `q gates [<gate>]`: every requirement and exact tag form of a gated tool, read from the table the gates judge by
//! (scripts/q-gates.mjs). The dry runs (`--draft`, `--check`, `--check-text`) are the JavaScript's.
//!
//! In a session no hook runs in, `q gates agent` answers with a refusal: what it would print is read to start an agent, and
//! nothing there would check what a writer does (KIT-T2584).

use hook_dispatch_rules::gate_protocol::{gate_names, gate_text, Protocol};
use kit_base::clock::Clock;

use crate::ctx::Ctx;
use crate::{unserved, Stop};

const DRY_RUNS: [&str; 3] = ["--draft", "--check", "--check-text"];
const DISPATCH: &str = "agent";

/// The text of the gate asked for in the project at `root`, or the list of gates.
pub fn gates(ctx: &Ctx, args: &[String], root: &str) -> Result<String, Stop> {
    let name = args.first().map(|name| name.to_lowercase()).unwrap_or_default();
    if name.is_empty() {
        return Ok(format!("gates: {}\nq gates <gate> prints the requirements and accepted tag forms of one.\n", gate_names().join(", ")));
    }
    if name == DISPATCH && unserved::is_unserved(&ctx.env) {
        return Err(Stop::Refused(unserved::NO_WRITERS.to_string()));
    }
    if args.get(1).is_some_and(|flag| DRY_RUNS.contains(&flag.as_str())) {
        return Err(Stop::HandOver);
    }
    let protocol = Protocol { env: &ctx.env, kit_root: &ctx.kit_root, clock: Clock::system() };
    let text = gate_text(&protocol, &name, Some(root)).map_err(Stop::message)?;
    text.ok_or_else(|| Stop::Refused(format!("q gates: unknown gate '{name}'. Gates: {}", gate_names().join(", "))))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use kit_base::Env;

    use super::*;
    use crate::ctx::join;

    const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

    fn ask(home: &str, session: &str, line: &str) -> Result<String, Stop> {
        let env = Env::from_pairs([("CLAUDE_HOME", home), ("CLAUDE_CODE_SESSION_ID", session)]);
        let args: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        gates(&Ctx::new(env, KIT.to_string(), KIT.to_string()), &args, KIT)
    }

    #[test]
    fn a_session_without_hooks_is_refused_the_forms_of_a_dispatch() {
        let home = join(&[&std::env::temp_dir().to_string_lossy(), &format!("kit-q-gates-{}", std::process::id())]);
        let served = join(&[&home, "claude-kit-served"]);
        fs::create_dir_all(&served).unwrap();
        assert!(ask(&home, "gone", "agent").is_ok(), "a service that marks nothing says nothing of a session");
        for name in ["watch-since", "heard"] {
            fs::write(join(&[&served, name]), "").unwrap();
        }
        for line in ["agent", "AGENT", "agent --draft a.json"] {
            for _ in 0..2 {
                assert_eq!(ask(&home, "gone", line), Err(Stop::Refused(unserved::NO_WRITERS.to_string())), "{line}");
            }
        }
        assert!(ask(&home, "gone", "question").is_ok());
        assert!(ask(&home, "heard", "agent").unwrap().starts_with("GATE agent: "));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_gates_are_named_and_the_dry_runs_handed_over() {
        assert!(ask("", "", "").unwrap().starts_with("gates: agent, plan, question, source, reply\n"));
        assert!(matches!(ask("", "", "build"), Err(Stop::Refused(text)) if text.contains("unknown gate 'build'")));
        assert_eq!(ask("", "", "question --draft a.json"), Err(Stop::HandOver));
    }
}

//! `q gates [<gate>]`: every requirement and exact tag form of a gated tool, read from the table the gates judge by
//! (scripts/q-gates.mjs). The dry runs (`--draft`, `--check`, `--check-text`) are in the crate `kit-gates`.
//!
//! In a session no hook runs in, `q gates agent` answers with a refusal: what it would print is read to start an agent, and
//! nothing there would check what a writer does (KIT-T2584).

use hook_dispatch_rules::gate_protocol::{gate_names, gate_text, Protocol};
use kit_base::clock::Clock;
use kit_base::local_path::LocalPath;
use kit_gates::{is_dry_run, Dry};
use kit_store::command;

use crate::ctx::Ctx;
use crate::fts::bring_level;
use crate::{unserved, Stop};

const DISPATCH: &str = "agent";

fn gate_of(args: &[String]) -> String {
    args.first().map(|name| name.to_lowercase()).unwrap_or_default()
}

/// A dispatch cannot be prepared in a session no hook runs in.
fn served(ctx: &Ctx, name: &str) -> Result<(), Stop> {
    if name == DISPATCH && unserved::is_unserved(&ctx.env) {
        return Err(Stop::Refused(unserved::NO_WRITERS.to_string()));
    }
    Ok(())
}

/// The answer of a dry run, None when the words ask for none. It is judged in the folder `forced_root`, or the caller's;
/// `root` is the project whose records are searched. The database is brought level first, so a draft that cites an item
/// written a moment ago is judged with it.
pub fn dry_run(ctx: &Ctx, args: &[String], root: &LocalPath, forced_root: Option<&LocalPath>) -> Result<Option<command::Answer>, Stop> {
    let name = gate_of(args);
    if !gate_names().contains(&name.as_str()) || !is_dry_run(&args[1..]) {
        return Ok(None);
    }
    served(ctx, &name)?;
    let notes = match bring_level(ctx, None) {
        Ok(notes) => notes,
        Err(Stop::Message(why)) => vec![format!("q: {why}")],
        Err(_) => Vec::new(),
    };
    let dir = forced_root.map_or_else(|| ctx.cwd.clone(), LocalPath::to_string);
    let dry = Dry { env: ctx.env.clone(), cwd: ctx.cwd.clone(), dir, store_root: root.to_string(), kit_root: ctx.kit_root.clone(), clock: Clock::system() };
    let mut answer = kit_gates::run(&dry, &name, &args[1..]);
    answer.stderr.insert_str(0, &notes.iter().map(|note| format!("{note}\n")).collect::<String>());
    Ok(Some(answer))
}

/// The text of the gate asked for in the project at `root`, or the list of gates.
pub fn gates(ctx: &Ctx, args: &[String], root: &LocalPath) -> Result<String, Stop> {
    let name = gate_of(args);
    if name.is_empty() {
        return Ok(format!("gates: {}\nq gates <gate> prints the requirements and accepted tag forms of one.\n", gate_names().join(", ")));
    }
    served(ctx, &name)?;
    let protocol = Protocol { env: &ctx.env, kit_root: &ctx.kit_root, clock: Clock::system() };
    let text = gate_text(&protocol, &name, Some(root.as_str())).map_err(Stop::message)?;
    text.ok_or_else(|| Stop::Refused(format!("q gates: unknown gate '{name}'. Gates: {}", gate_names().join(", "))))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use kit_base::Env;

    use super::*;
    use crate::ctx::join;

    const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

    fn kit() -> LocalPath {
        LocalPath::full(&join(&[KIT])).unwrap()
    }

    fn ask(home: &str, session: &str, line: &str) -> Result<String, Stop> {
        let env = Env::from_pairs([("CLAUDE_HOME", home), ("CLAUDE_CODE_SESSION_ID", session)]);
        let args: Vec<String> = line.split_whitespace().map(str::to_string).collect();
        gates(&Ctx::new(env, KIT.to_string(), KIT.to_string()), &args, &kit())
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
        for line in ["agent", "AGENT"] {
            for _ in 0..2 {
                assert_eq!(ask(&home, "gone", line), Err(Stop::Refused(unserved::NO_WRITERS.to_string())), "{line}");
            }
        }
        let gone = Env::from_pairs([("CLAUDE_HOME", home.as_str()), ("CLAUDE_CODE_SESSION_ID", "gone")]);
        let draft = ["agent", "--draft", "a.json"].map(str::to_string);
        assert_eq!(dry_run(&Ctx::new(gone, KIT.to_string(), KIT.to_string()), &draft, &kit(), None), Err(Stop::Refused(unserved::NO_WRITERS.to_string())));
        assert!(ask(&home, "gone", "question").is_ok());
        assert!(ask(&home, "heard", "agent").unwrap().starts_with("GATE agent: "));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_gates_are_named_and_an_unknown_one_is_refused() {
        assert!(ask("", "", "").unwrap().starts_with("gates: agent, plan, question, source, reply\n"));
        for line in ["build", "build --draft a.json"] {
            assert!(matches!(ask("", "", line), Err(Stop::Refused(text)) if text.contains("unknown gate 'build'")), "{line}");
        }
    }
}

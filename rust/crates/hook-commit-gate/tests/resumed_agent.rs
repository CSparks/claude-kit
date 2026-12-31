//! An agent that ended, or was stopped, with uncommitted files and was resumed commits them as its own (KIT-T2647). The hooks
//! are asked in the order Claude Code asks them. What they keep lies outside the kit's own folder, so a version of the kit
//! published in between reads the same.

use hook_commit_gate::CHECK;
use hook_core::testing::TestCall;
use hook_core::Call;
use kit_store::checkout_holder::{holders_dir, Claim, Holders};
use serde_json::{json, Value};
use tree_changes::testing::Repo;

const AGENT: &str = "a110c8fd67e7cf5bc";
const OTHER: &str = "a5dd47019298dd31e";
const FILES: [&str; 2] = ["src/a.mjs", "src/b.mjs"];
const NOT_MINE: &str = "that you do not claim";

fn call(repo: &Repo, payload: Value) -> Call {
    let mut call = TestCall::new(payload).cwd(&repo.dir.path("repo")).now_ms(kit_base::Clock::system().now_ms).build();
    call.env = repo.env.for_event();
    call
}

fn claim(repo: &Repo, agent: &str, rel: &str) {
    let (root, now_ms) = (repo.root(), kit_base::Clock::system().now_ms);
    let head = kit_base::repo_fs::head_commit(&root);
    Holders { dir: holders_dir(&repo.env) }.claim_file(&Claim { tree: &root, session: "S1", agent, label: "", rel, head: &head, now_ms });
}

/// What an Edit or Write of the agent leaves.
fn edit(repo: &Repo, agent: &str, rel: &str, content: &str) {
    let of = |event: &str| {
        let file = repo.dir.path(&format!("repo/{rel}"));
        call(repo, json!({
            "hook_event_name": event, "session_id": "S1", "agent_id": agent, "tool_use_id": "w1", "tool_name": "Write",
            "tool_input": { "file_path": file, "content": content }, "tool_response": {},
        }))
    };
    assert_eq!(hook_pre_write::CHECK.run(&of("PreToolUse")).expect("judged").refusal, None);
    repo.write(rel, content);
    hook_tool_write_record::CHECK.run(&of("PostToolUse")).expect("recorded");
    claim(repo, agent, rel);
}

/// The agent is stopped with the main thread's tool, or ends by itself.
fn end(repo: &Repo, agent: &str, by_the_main_thread: bool) {
    let payload = if by_the_main_thread {
        json!({ "hook_event_name": "PostToolUse", "session_id": "S1", "tool_name": "TaskStop", "tool_input": { "task_id": agent }, "tool_response": {} })
    } else {
        json!({ "hook_event_name": "SubagentStop", "session_id": "S1", "agent_id": agent })
    };
    hook_agent_roster::CHECK.run(&call(repo, payload)).expect("recorded");
}

/// The refusal of the agent's commit of all that is staged.
fn commit(repo: &Repo, agent: &str) -> String {
    let command = "git commit -m \"change KIT-T1\"";
    let payload = json!({ "hook_event_name": "PreToolUse", "session_id": "S1", "agent_id": agent, "tool_name": "Bash", "tool_input": { "command": command } });
    CHECK.run(&call(repo, payload)).expect("judged").refusal.unwrap_or_default()
}

/// A repo where the agent changed and staged both files while another agent works on a third.
fn at_work() -> Repo {
    let repo = Repo::new();
    FILES.iter().for_each(|file| edit(&repo, AGENT, file, "export const x = 3;\n"));
    claim(&repo, OTHER, "legacy/old.mjs");
    repo.git(&["add", "--", "src"]);
    repo
}

#[test]
fn a_resumed_agent_commits_what_it_changed_before_it_ended() {
    for by_the_main_thread in [false, true] {
        let repo = at_work();
        assert_eq!(commit(&repo, AGENT), "", "before it ends");
        end(&repo, AGENT, by_the_main_thread);
        assert_eq!(commit(&repo, AGENT), "", "resumed");
        // A second end keeps what the first one kept, beside what came since.
        edit(&repo, AGENT, FILES[0], "export const x = 4;\n");
        end(&repo, AGENT, by_the_main_thread);
        assert_eq!(commit(&repo, AGENT), "", "resumed twice");
        assert!(commit(&repo, "a967f80ea65c3b292").contains(NOT_MINE), "no other agent's");
    }
}

#[test]
fn what_another_writer_changed_or_a_commit_took_since_is_no_longer_its_own() {
    let repo = at_work();
    end(&repo, AGENT, false);
    edit(&repo, OTHER, FILES[1], "export const x = 5;\n");
    end(&repo, OTHER, false);
    claim(&repo, OTHER, "legacy/old.mjs");
    let refused = commit(&repo, AGENT);
    assert!(refused.contains(NOT_MINE) && refused.contains(FILES[1]) && !refused.contains(&format!("  {}\n", FILES[0])), "{refused}");

    let repo = at_work();
    end(&repo, AGENT, false);
    repo.git(&["commit", "-q", "-m", "x"]);
    repo.write(FILES[0], "export const x = 6;\n");
    repo.git(&["add", "--", "src"]);
    let refused = commit(&repo, AGENT);
    assert!(refused.contains(NOT_MINE) && refused.contains(FILES[0]), "{refused}");
}

#[test]
fn an_ended_agent_holds_nobody_up() {
    let repo = at_work();
    end(&repo, AGENT, false);
    let holders = Holders { dir: holders_dir(&repo.env) };
    let (root, now_ms) = (repo.root(), kit_base::Clock::system().now_ms);
    let live = holders.live_claimants(&root, now_ms, true).expect("read");
    assert!(live.iter().all(|claimant| claimant["agent"] == OTHER), "{live:?}");
    assert!(kit_store::agent_claims::claim_conflicts(&holders, &root, "S1", OTHER, FILES[0], now_ms, &repo.env).expect("read").is_empty());
}

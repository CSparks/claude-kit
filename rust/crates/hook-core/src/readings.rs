//! A check judges a shell command as it was sent, whole, and once more where the command calls the kit's program: `kit t
//! status` as `t status` ([`kit_base::kit_command`]). The call is refused when either reading is. What the first reading
//! refuses stays refused whatever the second says, so a command misread in the second is refused too often at worst.
//!
//! A command with lines that go on is judged both ways once more with those lines joined
//! ([`kit_shell::continued_lines::readings`]): no check has to know how a shell joins them. Only a refusal counts there.

use kit_base::jspath::{self, Style};
use kit_base::runtime_path::{is_sealed_runtime, runtime_root};
use kit_store::registry::kit_repo;
use serde_json::{Map, Value};

use crate::answer::Answer;
use crate::call::Call;
use crate::check::{Check, Verdict};
use crate::payload::Payload;

const KIT: [&str; 6] = ["kit", "kit.exe", "kit-q", "kit-q.exe", "kit-build", "kit-build.exe"];
/// The folder of programs in the kit's checkout and in a published copy.
const PROGRAMS: &str = "bin";

/// The check's verdict on every reading of the call.
pub fn judged(check: &dyn Check, call: &Call) -> Verdict {
    let sent = judged_by_name(check, call)?;
    let Some(joined) = call.payload.joined().filter(|_| !sent.is_refusal()) else { return Ok(sent) };
    Ok(match judged_by_name(check, &with_payload(call, joined)) {
        Ok(joined) if joined.is_refusal() => joined,
        Ok(_) => sent,
        Err(fault) => sent.fault(check.check_id(), fault),
    })
}

/// The check's verdict on the call as it stands and by the names of the kit's commands.
fn judged_by_name(check: &dyn Check, call: &Call) -> Verdict {
    let sent = check.run(call);
    let Some(second) = second_call(call) else { return sent };
    if sent.as_ref().is_ok_and(Answer::is_refusal) {
        return sent;
    }
    match (sent, check.run(&second)) {
        (_, Ok(named)) if named.is_refusal() => Ok(named),
        (Ok(sent), Ok(named)) => Ok(added(sent, named, call)),
        (Ok(sent), Err(fault)) => Ok(sent.fault(check.check_id(), fault)),
        (Err(fault), _) => Err(fault),
    }
}

fn with_payload(call: &Call, payload: &Payload) -> Call {
    Call { payload: payload.clone(), ..call.clone() }
}

/// The call by the names of the kit's commands, `None` where that is the call itself.
fn second_call(call: &Call) -> Option<Call> {
    Some(with_payload(call, &call.payload.second()?.payload))
}

/// The call in each reading a check judges, as it was sent first.
pub fn every_reading(call: &Call) -> Vec<Call> {
    let joined = call.payload.joined().map(|joined| with_payload(call, joined));
    std::iter::once(call.clone()).chain(joined).flat_map(|call| [second_call(&call), Some(call)].into_iter().rev().flatten()).collect()
}

/// What the second reading adds to an answer that lets the call pass.
fn added(sent: Answer, named: Answer, call: &Call) -> Answer {
    let mut out = sent;
    if let Some(input) = named.changed_input.filter(|input| keeps_command(input, call) && calls_this_kit(call)) {
        out.changed_input = Some(input);
    }
    if let Some(text) = named.context.filter(|text| out.context.as_ref() != Some(text)) {
        out = out.context(text);
    }
    if out.warnings != named.warnings {
        out.warnings.push_str(&named.warnings);
    }
    if out.notes != named.notes {
        out.notes.push_str(&named.notes);
    }
    if out.printed != named.printed {
        out.printed.push_str(&named.printed);
    }
    out.user_message = out.user_message.or(named.user_message);
    let known = out.faults.clone();
    out.faults.extend(named.faults.into_iter().filter(|fault| !known.contains(fault)));
    out
}

/// A change by the second reading may put something in front of the command and never alters it.
fn keeps_command(input: &Map<String, Value>, call: &Call) -> bool {
    input.get("command").and_then(Value::as_str).is_some_and(|command| command.ends_with(call.payload.command()))
}

/// Whether every program read as the kit's is the kit: its bare name, or a full path into the folder of programs of the
/// checkout or of a published copy.
fn calls_this_kit(call: &Call) -> bool {
    let style = Style::native();
    let full = |path: &str| jspath::resolve(style, &call.cwd, &[path]);
    let same = |a: &str, b: &str| !b.is_empty() && full(a).eq_ignore_ascii_case(&full(b));
    let checkout = kit_repo(&call.env).unwrap_or_default();
    let is_ours = |program: &String| {
        if KIT.iter().any(|name| program.eq_ignore_ascii_case(name)) {
            return true;
        }
        if !jspath::is_absolute(style, program) {
            return false;
        }
        let folder = jspath::dirname(style, &full(program));
        let copy = jspath::dirname(style, &folder);
        let is_published = is_sealed_runtime(&copy, &call.cwd, &call.env) && same(&jspath::dirname(style, &copy), &runtime_root(&call.env));
        let is_known = is_published || same(&copy, &checkout) || same(&copy, &call.kit_root);
        is_known && jspath::basename(style, &folder).eq_ignore_ascii_case(PROGRAMS)
    };
    call.payload.second().is_some_and(|second| second.programs.iter().all(is_ours))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::TestCall;

    /// Refuses a command that holds `bad` or a line of `t`, and puts `X=1` in front of one with a line of `claims`.
    struct Judge;

    impl Check for Judge {
        fn name(&self) -> &'static str {
            "judge"
        }

        fn check_id(&self) -> &'static str {
            "judge"
        }

        fn run(&self, call: &Call) -> Verdict {
            let command = call.payload.command();
            let runs = |name: &str| command.lines().any(|line| line.starts_with(name));
            if command.contains("bad") || runs("t ") {
                return Ok(Answer::refuse(command));
            }
            if runs("claims") {
                let mut input = call.payload.written_input().clone();
                input.insert("command".into(), json!(call.payload.as_written(&format!("X=1 {command}"))));
                return Ok(Answer::pass().change_input(input));
            }
            Ok(Answer::pass())
        }
    }

    fn told(command: &str) -> Answer {
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": command } });
        let call = TestCall::new(payload).cwd("D:/x").kit_root("D:/kit").env("CLAUDE_KIT_RUNTIME", "D:/runtime").env("CLAUDE_KIT_REPO", "D:/dev/claude-kit");
        call.run(&Judge).expect("judged")
    }

    #[test]
    fn a_call_is_refused_when_either_reading_is() {
        assert_eq!(told("kit t x").refusal.as_deref(), Some("kit \nt x"));
        for command in [r#""$(bad)/claude-kit/bin/kit" q x"#, r#"kit-build --kit "$(bad)" cargo test"#, "kit-build --kit bad cargo test", "kit bad"] {
            assert_eq!(told(command).refusal.as_deref(), Some(command));
        }
        assert_eq!(told("kit q x"), Answer::pass());
    }

    #[test]
    fn a_call_is_refused_when_its_joined_lines_are_and_gains_nothing_by_them() {
        assert_eq!(told("ls; b\\\nad").refusal.as_deref(), Some("ls; bad"));
        assert_eq!(told("k\\\nit t x").refusal.as_deref(), Some("kit \nt x"));
        assert_eq!(told("# x \\\nbad").refusal.as_deref(), Some("# x \\\nbad"));
        assert_eq!(told("# x \\\nb\\\nad").refusal.as_deref(), Some("# x \\\nbad"));
        assert_eq!(told("cla\\\nims --done a"), Answer::pass());
    }

    #[test]
    fn a_refused_call_is_told_in_every_reading() {
        let payload = json!({ "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": { "command": "kit t \\\nx" } });
        let commands: Vec<String> = every_reading(&TestCall::new(payload).build()).iter().map(|call| call.payload.command().to_string()).collect();
        assert_eq!(commands, ["kit t \\\nx", "kit \nt \\\nx", "kit t x", "kit \nt x"]);
    }

    #[cfg(windows)]
    #[test]
    fn only_the_kits_own_program_gets_what_the_second_reading_grants() {
        let changed = |command: &str| told(command).changed_input.map(|input| input["command"].as_str().unwrap_or_default().to_string());
        for ours in ["kit", "kit.exe", "D:/dev/claude-kit/bin/kit", "d:/dev/claude-kit/x/../bin/kit.exe", "D:/kit/bin/kit", "D:/runtime/current/bin/kit.exe", "D:/runtime/62111ece/bin/kit.exe"] {
            assert_eq!(changed(&format!("{ours} claims --done a")), Some(format!("X=1 {ours} claims --done a")));
        }
        for foreign in [
            "D:/x/claude-kit-evil/bin/kit",
            "D:/dev/claude-kit/bin/../evil/bin/kit",
            "D:/dev/claude-kit/kit",
            "D:/runtime/evil/bin/kit",
            "D:/runtime/current/a/bin/kit",
            "./kit",
            "../dev/claude-kit/bin/kit",
        ] {
            assert_eq!(changed(&format!("{foreign} claims --done a")), None, "{foreign}");
        }
    }
}

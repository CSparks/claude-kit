//! Stop (hooks/prose-ask-gate.mjs): a request to the maintainer, or "work waits on you", written in prose instead of a
//! questionnaire is held once per distinct sentence, and a process failure is filed.

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::filing::{file_process_failure, filing};
use hook_reply_rules::prose_ask::{prose_ask_matches, ProseAsk};
use hook_reply_rules::prose_ask_rewording::{rewording_for, rewrite_sentence, CONCRETE_LEAD};
use hook_reply_rules::quiet_advice::ask_or_quiet;
use hook_reply_rules::stop::{closing_text, digest, field, reached, session, set, turn, unmarked};
use kit_base::jspath::{self, Style};
use kit_store::exclusions::{exclude_footer, path_excluded};
use kit_store::frameworks::block_once::first_sighting;
use kit_store::unbounded::unbounded_root;

pub const CHECK: &dyn Check = &ProseAskGate;

const CHECK_ID: &str = "prose-ask";
const QUESTION_TOOLS: [&str; 2] = ["AskUserQuestion", "request_user_input"];
const BRAINSTORMING: [&str; 2] = ["brainstorming", "superpowers:brainstorming"];
const SENTENCE_SHOWN_UNITS: usize = 240;

const DAY_LINES: [&str; 10] = [
    "His rule: \"If you need something, that needs to be a questionnaire or it's a process failure.\" Send the AskUserQuestion THIS turn:",
    "a plain summary first, the recommended option first with (Recommended) prepended to its label (q gates question). No prose version of",
    "it, no rewording that keeps the ask. A choice you can make and reverse yourself: make it and report it, never park it in a trailing",
    "line. An action only he can perform is an option too. A brainstorming skill's \"end with the question\" never overrides this: clarifying",
    "questions that are a wait go in the AskUserQuestion too (KIT-T1230). A hedged hand-back (\"if you meant X, tell me\", \"I can do Y if you",
    "want\") is the same ask (KIT-T1229). A closing question that offers named options, states a pick, or opens \"Which ...?\", is the same ask: the",
    "options go in the AskUserQuestion, brainstorming skill wording included (KIT-T1235); only an open question asking his view, with no pick,",
    "no lettered or numbered options and no wait, stands while that skill is active (KIT-T1733). A rollup heading (\"Waiting on you:\", \"Needs your decision:\",",
    "\"Open for you:\", \"Decisions for you:\") with list items under it is the same ask: each item is a ready decision, so send ONE AskUserQuestion",
    "(one question per decision, summary first, recommended option first) and keep the rollup to what happened (KIT-T1312).",
];
const FIX_LINE: &str = "The fix: make the call and report it, or send AskUserQuestion.";

pub struct ProseAskGate;

fn shown(text: &str) -> String {
    String::from_utf16_lossy(&text.encode_utf16().take(SENTENCE_SHOWN_UNITS).collect::<Vec<u16>>())
}

/// The asks the gate acts on: the closing reply (hard and soft) first, then the messages no Stop gate has read yet
/// (hard only). While brainstorming, a question that only asks his view stands.
fn first_ask(call: &Call) -> Option<ProseAsk> {
    let turn = turn(call);
    let discussion = turn.as_ref().is_some_and(|t| t.last_user.ends_with('?'));
    let brainstorming = digest(call).is_some_and(|d| BRAINSTORMING.contains(&d.skill.as_str()));
    let asks = |text: &str| {
        let found = prose_ask_matches(&unmarked(text, CHECK_ID, false));
        found.into_iter().filter(move |m| !(brainstorming && m.discussable == Some(true)))
    };
    let closing = asks(&closing_text(call)).find(|m| m.hard || !discussion);
    closing.or_else(|| {
        let blocks = turn.iter().flat_map(|t| &t.blocks).filter(|b| b.after_stop && b.kind == "text");
        blocks.filter_map(|b| asks(&b.text).find(|m| m.hard)).next()
    })
}

/// What passes when nothing waits on him: the wording that names who acts instead of addressing him.
fn describing_lines(ask: &ProseAsk) -> Vec<String> {
    let rewording = rewording_for(&ask.phrase);
    let mut lines = vec![
        format!("If nothing waits on him and the sentence only describes {}, name who acts and say it without addressing him, for example:", rewording.kind),
        format!("  \"{}\"", rewording.example),
    ];
    if let Some(swapped) = rewrite_sentence(&ask.sentence, &ask.phrase) {
        lines.push(CONCRETE_LEAD.to_string());
        lines.push(format!("  \"{}\"", shown(&swapped)));
    }
    lines
}

fn message(call: &Call, ask: &ProseAsk, root: &str) -> String {
    let mut lines = vec![
        String::new(),
        format!("Prose request to the maintainer (KIT-T1130, KIT-T1136, KIT-T1151, GG-D088): your closing reply says \"{}\" outside a questionnaire:", ask.phrase),
        format!("  \"{}\"", shown(&ask.sentence)),
    ];
    let day = DAY_LINES.iter().chain([&FIX_LINE]).map(|line| line.to_string()).collect();
    lines.extend(ask_or_quiet(root, day, &call.env, call.clock));
    lines.extend(describing_lines(ask));
    lines.join("\n")
}

fn file(call: &Call, ask: &ProseAsk, root: &str) -> String {
    let project = jspath::basename(Style::native(), root);
    let title = format!("PROCESS FAILURE ({project} main thread): a reply said work waits on the maintainer (\"{}\") with no questionnaire", ask.phrase);
    let detail = format!("Stop gate prose-ask (KIT-T1151, GG-D088) blocked: {}", shown(&ask.sentence));
    file_process_failure(call, filing(CHECK_ID, Some(session(call)), title, detail, &project))
}

impl Check for ProseAskGate {
    fn name(&self) -> &'static str {
        "prose-ask-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if set(call, "stop_hook_active") || !call.agent().is_empty() {
            return Ok(Answer::pass());
        }
        let adopted = call.adopted().then(|| call.root());
        let Some(root) = adopted.or_else(|| unbounded_root(&call.env, &call.cwd)).filter(|root| !path_excluded(root, CHECK_ID, ".")) else {
            return Ok(Answer::pass());
        };
        let Some(ask) = first_ask(call) else { return Ok(Answer::pass()) };
        if !field(call, "transcript_path").is_empty() && reached(call, &QUESTION_TOOLS) {
            return Ok(Answer::pass());
        }
        // Not recorded as held once the block can no longer arrive.
        if call.time_is_up() || !first_sighting(&format!("prose-ask-{}", session(call)), &ask.sentence, &call.env) {
            return Ok(Answer::pass());
        }
        let filed = file(call, &ask, &root);
        Ok(Answer::refuse(format!("{}\n{filed}\n{}", message(call, &ask, &root), exclude_footer(CHECK_ID, &call.transcript()))))
    }
}

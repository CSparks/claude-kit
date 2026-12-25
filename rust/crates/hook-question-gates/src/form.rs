//! The gates that judge the questionnaire by itself and the turn around it: question-gate, question-brief-gate,
//! question-wait-gate, question-bundle-gate, question-standalone-gate and quiet-hours-gate.

use hook_dispatch_rules::question_ready::readiness_problems;
use hook_dispatch_rules::question_standalone::{standalone_problems, standalone_rule};
use hook_reply_rules::prose_ask::has_hard_ask;
use hook_reply_rules::question_bundle::{bundle_shortfalls, bundled_options, has_bundle_checked};
use hook_reply_rules::question_text::{description, header, label, list, options, question, whole};
use hook_reply_rules::stop_rules_config::{in_quiet_hours, now_date, quiet_hours, QUIET_REASON};
use hook_reply_rules::wait_offer::{has_wait_checked, option_wait_offers, WAIT_MAX_SECONDS};
use kit_store::block_triage::triage_footer;
use kit_store::tickets::gate_tokens::{BUNDLE_CHECKED, EMERGENCY, WAIT_CHECKED};
use serde_json::Value;

use crate::patterns::pattern;
use crate::{refused, Asked, Said};

const MARKER: &str = "(Recommended)";
const MAX_QUOTED: usize = 200;
const ANSWER_MIN_WORDS: usize = 20;
const CODEX_TOOL: &str = "request_user_input";

/// `request_user_input` puts the marker at the end of a label.
fn marked(text: &str, at_end: bool) -> bool {
    let value = text.trim().to_lowercase();
    let marker = MARKER.to_lowercase();
    if at_end { value.ends_with(&marker) } else { value.starts_with(&marker) }
}

fn multi(question: &Value) -> bool {
    question.get("multiSelect").and_then(Value::as_bool).unwrap_or(false)
}

pub(crate) fn recommended(asked: &Asked) -> Result<Said, String> {
    let tool = asked.call.payload.tool_name();
    let at_end = tool == CODEX_TOOL;
    let starts = if at_end { "ends" } else { "starts" };
    let mut problems: Vec<String> = Vec::new();
    for (i, q) in list(asked.questions).iter().enumerate() {
        let offered = options(q);
        if offered.is_empty() {
            continue;
        }
        let name = [header(q), question(q)].into_iter().find(|n| !n.is_empty()).map_or_else(|| format!("question #{}", i + 1), str::to_string);
        let first_marked = offered.iter().position(|o| marked(label(o), at_end));
        match first_marked {
            None if offered.iter().any(|o| pattern!(r"(?i)(?-u:\b)recommended(?-u:\b)").is_match(description(o))) => {
                problems.push(format!("\"{name}\": the word \"Recommended\" appears in an option DESCRIPTION, but no option LABEL {starts} with"));
                problems.push(format!("\"{MARKER}\" — so the marker renders nowhere and the recommendation is invisible. Move it to"));
                problems.push("the LABEL of the option you recommend, and put that option FIRST.".to_string());
                problems.push(String::new());
            }
            None => {
                let how = if at_end { "suffix" } else { "prefix" };
                problems.push(format!("\"{name}\": No option carries a recommendation. EVERY question needs one: {how} the recommended"));
                problems.push(format!("option's LABEL with \"{MARKER}\" and list it FIRST."));
                problems.push(String::new());
            }
            Some(at) if at != 0 && !multi(q) => {
                problems.push(format!("\"{name}\": An option is marked \"{MARKER}\" but it is not FIRST (first is \"{}\").", label(&offered[0]).trim()));
                problems.push("Reorder so the recommended option leads.".to_string());
                problems.push(String::new());
            }
            Some(_) => {}
        }
    }
    if problems.is_empty() {
        return Ok(Said::default());
    }
    let active = Some(tool).filter(|t| !t.is_empty()).unwrap_or("AskUserQuestion");
    let shown = if at_end { format!("Do X {MARKER}") } else { format!("{MARKER} Do X") };
    let mut lines = vec![
        String::new(),
        format!("BLOCKED: non-compliant {active} (KIT-T086)."),
        format!("  Rule: recommended option FIRST; its LABEL must {} with `{MARKER}`, not the description.", if at_end { "end" } else { "start" }),
        String::new(),
    ];
    lines.extend(problems);
    lines.extend([
        String::new(),
        "  options: [".to_string(),
        format!("    {{ label: \"{shown}\", description: \"why X is the recommendation\" }},  // FIRST"),
        "    { label: \"Do Y\",                 description: \"the alternative\" },".to_string(),
        "  ]".to_string(),
        String::new(),
        "For multiSelect, prepend the marker to EACH recommended option's label (order relaxed).".to_string(),
        String::new(),
        "Every requirement of a questionnaire, before you resend: q gates question".to_string(),
        triage_footer(&asked.transcript),
    ]);
    Ok(refused(lines))
}

pub(crate) fn ready(asked: &Asked) -> Result<Said, String> {
    let check = "question-ready";
    let Some(turn) = &asked.turn else { return Ok(Said::default()) };
    let questions = list(asked.questions);
    if questions.is_empty() || (!asked.root.is_empty() && asked.call.excluded(check, ".")) {
        return Ok(Said::default());
    }
    let answered = turn.prose.split_whitespace().count() >= ANSWER_MIN_WORDS || has_hard_ask(&turn.prose);
    let problems = readiness_problems(&turn.last_user, questions, answered);
    if problems.is_empty() {
        return Ok(Said::default());
    }
    let mut lines = vec!["BLOCKED: this questionnaire is not ready to send (KIT-D129, KIT-T846).".to_string(), String::new(), "The topic is not ready to ask:".to_string()];
    lines.extend(problems.iter().map(|p| format!("  - {}: {}", p.part, p.wanted)));
    lines.extend([
        "  Discuss it in prose first; ask once it has converged and the choice is his.".to_string(),
        String::new(),
        format!("In this turn (KIT-T1665): write the prose answer to his question ({ANSWER_MIN_WORDS}+ words) above a tool call other than the"),
        "questionnaire (the dry run q gates question --draft <file.json> serves), then send the questionnaire in the next message:".to_string(),
        "that prose is on disk by then and this check passes. Never end the turn with the follow-up choice in prose (the prose-ask".to_string(),
        "Stop gate refuses it). With no choice to put to him yet, end the turn on the answer alone, with no choice in it.".to_string(),
        String::new(),
        "Every requirement of a questionnaire: q gates question".to_string(),
        asked.footer(check),
    ]);
    Ok(refused(lines))
}

pub(crate) fn wait(asked: &Asked) -> Result<Said, String> {
    let check = "question-wait";
    if list(asked.questions).is_empty() || !asked.judges(check) {
        return Ok(Said::default());
    }
    let at_end = asked.call.payload.tool_name() == CODEX_TOOL;
    let mut lines = Vec::new();
    for q in list(asked.questions).iter().filter(|q| !has_wait_checked(&whole(q))) {
        for option in options(q).iter().filter(|o| marked(label(o), at_end)) {
            for offer in option_wait_offers(label(option), description(option)) {
                let quoted: String = offer.unit.chars().take(MAX_QUOTED).collect();
                lines.push(format!("  the recommended option \"{}\": \"{}\" ({} s) — \"{quoted}\"", label(option).trim(), offer.phrase, offer.seconds));
            }
        }
    }
    if lines.is_empty() {
        return Ok(Said::default());
    }
    lines.insert(0, format!("BLOCKED: this questionnaire recommends accepting a wait over {WAIT_MAX_SECONDS} seconds (KIT-T1480); no recorded ruling says the maintainer accepts it."));
    lines.extend([
        String::new(),
        "A user-visible wait of minutes (load, build, launch) is the maintainer's to accept, never a default recommendation.".to_string(),
        "Fix: recommend the option that removes or shortens the wait, or put the wait to him as a plain choice with his recorded time budget (q fts <terms>);".to_string(),
        format!("when a recorded ruling bounds it, or none applies, add {} to the question text saying which.", WAIT_CHECKED.form),
        String::new(),
        asked.footer(check),
    ]);
    Ok(refused(lines))
}

pub(crate) fn bundle(asked: &Asked) -> Result<Said, String> {
    let check = "question-bundle";
    if list(asked.questions).is_empty() || !asked.judges(check) {
        return Ok(Said::default());
    }
    let open: Vec<Value> = list(asked.questions).iter().filter(|q| !has_bundle_checked(&whole(q))).cloned().collect();
    let short = bundle_shortfalls(bundled_options(&Value::Array(open)));
    if short.is_empty() {
        return Ok(Said::default());
    }
    let mut lines = vec!["BLOCKED: an option bundles several decisions under one label and the questionnaire does not list them (RDG-D176, KIT-T1515).".to_string()];
    lines.extend(short.iter().map(|b| {
        let said = if b.count == 0 { String::new() } else { format!("the label says {}, ", b.count) };
        let given = if b.of_siblings { "other options" } else { "option description" };
        let found = b.parts.len();
        format!("  \"{}\" ({}): {said}the {given} give {found} part{}", b.label, b.header, if found == 1 { "" } else { "s" })
    }));
    lines.extend([
        String::new(),
        "The maintainer cannot answer \"accept all four\" without knowing the four. Fix: split the bundle into one question per decision, or list every part in the option description".to_string(),
        "(one part per semicolon, as many as the label says) and name each part, with what it does and costs, in the summary above the call.".to_string(),
        format!("When the label is one decision on purpose, add {} to the question text.", BUNDLE_CHECKED.form),
        String::new(),
        asked.footer(check),
    ]);
    Ok(refused(lines))
}

pub(crate) fn standalone(asked: &Asked) -> Result<Said, String> {
    let check = "question-standalone";
    if list(asked.questions).is_empty() || !asked.judges(check) {
        return Ok(Said::default());
    }
    let problems = standalone_problems(asked.questions);
    if problems.is_empty() {
        return Ok(Said::default());
    }
    let mut lines = vec!["BLOCKED: the questionnaire does not make sense on its own (KIT-D182, KIT-T1741). The maintainer may see only the dialog while it is open.".to_string()];
    lines.extend(problems.iter().map(|p| format!("  \"{}\" {}: {}", p.header, p.place, p.why)));
    lines.extend([
        String::new(),
        format!("Rule: {}.", standalone_rule()),
        "Fix: write the question line as what is being decided (\"What does Save as ensemble store: only the tracks Chris selects, or every track".to_string(),
        "with a role?\"), and give each option what it does on a real example (\"Saves only the tracks Chris picks, for example bass and drums as".to_string(),
        "a rhythm section\"). Keep the summary block above the call as reply text, never inside the questionnaire (KIT-D173).".to_string(),
        "Dry run: q gates question --draft <file.json>.".to_string(),
        String::new(),
        asked.footer(check),
    ]);
    Ok(refused(lines))
}

pub(crate) fn quiet(asked: &Asked) -> Result<Said, String> {
    let check = "quiet-hours";
    if !asked.judges(check) {
        return Ok(Said::default());
    }
    let Some(hours) = quiet_hours(&asked.root) else { return Ok(Said::default()) };
    let call = asked.call;
    if !in_quiet_hours(Some(&hours), now_date(&call.env, call.clock)) {
        return Ok(Said::default());
    }
    if hours.emergency && list(asked.questions).iter().any(|q| EMERGENCY.is_in(question(q))) {
        return Ok(Said::default());
    }
    let exemption = if hours.emergency {
        format!("A question only he can answer, in an emergency: {} in the question text.", EMERGENCY.form)
    } else {
        "The emergency exemption is off in this project (quiet_hours_emergency: false).".to_string()
    };
    Ok(refused(vec![
        format!("BLOCKED: {QUIET_REASON} (KIT-T1889, RDG-D277; quiet hours {}).", hours.label),
        "Record each reversible choice you make in its ticket and in the morning rollup; a choice that cannot be reversed stays parked with the work around it done.".to_string(),
        exemption,
        String::new(),
        asked.footer(check),
    ]))
}

// rule-block — the fixed block of tooling and process rules every session and every agent starts from (KIT-T1463). One line
// per rule, no size filter: each rule the maintainer states as a rule joins the list the turn it is recorded
// (`t decide`). The block is a session-start message of its own (rules-start.mjs, on every start, resume, clear and
// compaction, KIT-D201), the first context a SubagentStart hook hands an agent, and the first body section of every
// agent definition (agents/*.md, verbatim; hooks/rule-block.test.mjs and rules-start.test.mjs hold them to it).
//
// How edits and builds go together stands after it in both start messages and nowhere else (KIT-D240): the one home of that text.
//
//   RULES            -> the rule lines, without bullets
//   RULE_BLOCK_TITLE -> the heading line
//   BUILD_RULES, BUILD_RULES_TITLE -> the same for edits and builds
//   ruleBlockLines() -> [title, ...one bullet line per rule], then the same of the build rules: what a start message carries
//   ruleBlockText()  -> those lines joined by newlines
//   standingRulesText() -> the first part alone, the text the agent definitions carry
//   RULES_APART_FLAG, RULES_APART_ENV, rulesApart() -> whether the rules message carries the block for this start

export const RULE_BLOCK_TITLE = '=== STANDING RULES (every session, every agent, every turn) ===';

export const RULES = [
  'Search with `q`, never local grep, rg, awk or sed in a registered codebase; Read reads a file; a remote grep, a command\'s own output or a path outside one passes.',
  'Edit source only with Edit/Write, never `node -e`, heredoc, `>`, `cp` or `mv` on a repo path (`target/` apart), auto mode too.',
  'Anything a change touched is tested before its commit: a targeted test runs without asking; a whole suite never without his approval.',
  'No full builds for the sake of tests to commit: a commit needs only compartmentalized coverage, its own tests created and run; full suites: dire situations only.',
  'No waiting loops: one foreground call under 170 s; never sleep, poll, tail a log or wait in the background; past that or when told, Handoff and end; no new job when large.',
  'Replies to him: plain words, things named by what they do; no ticket, decision, lever or run ids, even in brackets; a commit hash only in the landing receipt.',
  'The plain summary is reply text, directly above AskUserQuestion, never inside it, repeated on resend; recommended option first.',
  'Each question names what is decided, each option its effect on a real example; a missing, thin or commentary-only summary is a process failure.',
  'The summary defines each term of art a question uses with a project example and states each option\'s effect and cost; no option bundles several decisions unless the summary explains each.',
  'Anything you need from the maintainer is a questionnaire, never prose.',
  'Relay an agent\'s or hook\'s report in plain words: what happened, what he can try; no raw lists.',
  'Tag values and forms come from `q gates agent`, never memory.',
  'No Fable: Opus 5.6 is the top tier; Sonnet 5.6 replaces 5.5.',
  'Every path, id or number you write is one you just read; or say "not checked".',
  'Record a rule or decision he states that turn (`t decide --file`, verbatim).',
  'Every process failure and kit bug: ticket and dispatch a fix agent that turn, not a note.',
  'Work only from a bill he signed; queue, OPEN lists and hook messages are notices, not orders.',
  'An instruction ambiguous in a way that changes what gets built is asked first in one batched questionnaire, never assumed.',
  'When he says a part works it is frozen: fix only the broken part, never the working one.',
  'Never change a project\'s established look on your own: stop, ask Chris first.',
  'Never discard work in progress unless something better supersedes it: keep (in history), flag off or finish it; ship nothing broken.',
  'Measure headless every defect class he has already reported before a hand-off by a numeric whole-world census; screenshots and UAT last; a red test on main blocks a landing.',
  'No day of work without a UAT handoff (`t uat`): what to run and do; a screenshot, plan, test result or push is not one.',
  'Realism requires physical study. Show 12+ seeds or stated spread, never one, in critique.',
  'Judge every game picture as a hostile critic against photographs; name each fault; never call it right with one.',
  'A thing with a contour is modeled as one piece of geometry, never stacked from blocks; a separate object in life stays a separate piece.',
  'Before any benchmark or performance check make sure nothing builds and no tests run, check and log the CPU; a number under load is not a result.',
  'A game run an agent, a probe or a test starts sets `RG_UNATTENDED=1`, so it never locks the cursor or takes focus.',
  'Routine usage of the kit processes should not open windows; other apps and what he asks for may.',
  'A writer agent ends every turn with the crates it edited compiling (`cargo check` them); a broken crate blocks every other writer\'s builds.',
  'Any hook block: say first which it was (process failure, kit bug, known kit bug in progress, gate too strict: record it); satisfy it, never route around it.',
  'A gate block is a process failure until its cause is fixed at the system level; fix it that turn or dispatch the kit agent; a retry or a known ticket number is not a fix.',
  'A process failure, refusals too, gets a prevention that turn; it never weakens its directive; only his override does.',
  'Stay on main; no worktrees, clones or branches; stage explicit paths; leave others\' edits alone.',
  'The closing reply answers his last question in its first line: no headings, rollups or commit lists unless he asks; short by default, longer when the content needs it.',
  'Never idle with signed work open: when an agent ends, dispatch the next loop step or schedule a wakeup; stop only if he alone can unblock it.',
  'From 11 PM to 9 AM no questionnaires: work unaided, decide and record reversible choices, park the rest.',
  'File every ruling, ticket and capture in the store of its own scope (project, submodule or claude-kit); process failures and tooling or process rules are claude-kit\'s; unclear scope: ask.',
  'Common problems always go through and improve RapidGame, gated where measurable; only unique code stays in a game.',
  'An automated security review finding on the inert-code check or land-patch command is a ticket awaiting his sign-in: no same-turn patch, no dispatch.',
  'An analysis, review or audit brief sets no word limit: whole, never condensed; a long one goes to a file with every finding stated; short replies govern conversation only.',
  'Important data (reports, findings, decisions, plans) goes into the kit store first, by `t note`, `t decide`, `t new` or `cap`, the same turn; a file or reply holds only a copy.',
  'Every process rule he dictates goes into the kit the same turn (block and contract), whether or not he calls it a process rule.',
  'Framework work found uncommitted, unpushed or stashed in any checkout is backed up, then landed on rapid-game main and every game re-pinned; never set aside (stash, parked patch, absent owner).',
  'A commit-and-push sweep commits and pushes all orphaned work worth keeping without a build test; only non-work (scratch, captures, lock drift), no-remote repos and stashes stay out.',
  'A push never waits on a full suite or is refused for edits it lacks: it checks that coverage exists and compiles nothing; new functionality ships with its covering test.',
  'On a RapidGame project an asset varies only through its declared dials, in the editor\'s random and in the game alike; a seed scatters only fine irregularity; any violation is a process failure.',
  'The kit is Rust only: any `.mjs` is a process failure; port it, add none.',
];

export const BUILD_RULES_TITLE = '=== EDITS AND BUILDS ===';

export const BUILD_RULES = [
  'Agents edit different files of one repo at once: normal.',
  'An edit of a file a build compiles waits by itself, up to 240 s, then lands: just send it, no `builds --wait`. Refused at the limit: work on what no build reads, then send it again first.',
  'Finish one change\'s edits, then ask for its build once, in a later message: plain cargo through the shims. Matching builds share one compile, others queue; never go around it or to another target folder.',
  'New name or signature: add new, move users, drop old (one file: or one Edit).',
  'While a build runs: read, plan, write unbuilt files.',
  'Wait and Rust runner build receipts: `builds --log [project] [--since 2h] [--failed]`.',
];

const MAINTAINER_PARAGRAPH = /^\*\*Maintainer:\*\*/m;

// The step `t decide` prints after recording a decision the maintainer stated: a tooling or process rule joins RULES the
// same turn (cap feature to the kit store and the kit agent, or an edit of this file in the kit checkout).
export const ruleRecordStep = (draftText) => (MAINTAINER_PARAGRAPH.test(draftText)
  ? 'STANDING RULES: if this is a tooling or process rule he stated, add one line to the block the same turn: hooks/lib/rule-block.mjs (RULES) in the claude-kit checkout, then agents/*.md via `node scripts/sync-rule-block-agents.mjs` (the rule-block test checks them); `cap feature "standing rules block: <rule>" --project claude-kit` and dispatch the kit agent.'
  : '');

const section = (title, rules) => [title, ...rules.map((r) => `- ${r}`)];

export const standingRulesText = () => section(RULE_BLOCK_TITLE, RULES).join('\n');

export const ruleBlockLines = () => [...section(RULE_BLOCK_TITLE, RULES), ...section(BUILD_RULES_TITLE, BUILD_RULES)];

export const ruleBlockText = () => ruleBlockLines().join('\n');

// A registration line that also runs rules-start.mjs passes this flag to the orientation and the compaction digest; the
// launcher turns it into the environment value below, and those hooks then leave the block to the rules message. A
// session started from an older registration passes no flag, so they keep printing it and the rules are never lost.
export const RULES_APART_FLAG = '--rules-apart';
export const RULES_APART_ENV = 'CLAUDE_KIT_RULES_APART';
export const rulesApart = () => process.env[RULES_APART_ENV] === '1';

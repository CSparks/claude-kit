// gate-protocol — every requirement and accepted tag form of the gates a session meets before its first call to a
// gated tool (KIT-T898, KIT-D147). `q gates <gate>` prints gateText(name); check ids come from the modules that
// enforce them, tag forms from gate-tokens.mjs, the summary rule from question-brief.mjs.
//   GATES -> { agent, question }: { title, hooks, reminder?, checks: [{ check, wants[], tokens[], digest? }] }; `digest` lists the tags the compaction digest prints for a check that has more than one
//   gateText(name, { root }) -> the printable protocol, or null for an unknown name; with a root, the conformance row
//     names the test the check matches in that checkout (KIT-T1098); the agent gate ends with the capability table's jobs
//     and each agent type's default job (KIT-T1105);  gateNames() -> the gate names
//   gateDigest(gates?) -> the few lines a compaction start prints: per gate, each check's tag form, a long placeholder cut to its first words (KIT-T1053, KIT-T1615)

import { LABEL_CHECK, LABEL_REQUIREMENTS } from './dispatch-label.mjs';
import { TOKENS } from './gate-tokens.mjs';
import { jobIds, jobsSection } from './gate-jobs.mjs';
import { STALE_TABLE_CHECK } from './capability-stale.mjs';
import { DIFFICULTY_CHECK } from '../dispatch-difficulty.mjs';
import { acceptedValueLines, tierBands } from './difficulty.mjs';
import { BRIEF_CHECK as BRIEF_GROUNDED_CHECK } from '../dispatch-brief.mjs';
import { BROKER_OWNED_CHECK } from '../dispatch-broker.mjs';
import { CONFORMANCE_CHECK, conformanceTestsFor } from '../dispatch-conformance.mjs';
import { HANDOFF_CHECK } from '../dispatch-context.mjs';
import { ESCALATION_CHECK } from '../dispatch-escalation.mjs';
import { HOLDER_CHECK } from '../dispatch-holder.mjs';
import { JOB_CHECK } from '../dispatch-job.mjs';
import { LESSONS_CHECK } from '../dispatch-lessons.mjs';
import { RULINGS_CHECK } from '../dispatch-rulings.mjs';
import { PRIOR_WORK_CHECK } from '../dispatch-prior-work.mjs';
import { FRAMEWORK_CHECK } from '../dispatch-framework.mjs';
import { DECISIONS_CHECK } from '../dispatch-decisions.mjs';
import { FIXED_LOOK_CHECK } from '../dispatch-fixed-look.mjs';
import { UI_CHECK } from '../dispatch-ui.mjs';
import { MIN_SEEDS, SEEDS_CHECK } from '../dispatch-seeds.mjs';
import { BACKGROUND_RUN_CHECK } from '../dispatch-background-run.mjs';
import { TESTS_CHECK } from '../dispatch-tests.mjs';
import { TREE_PROJECT_CHECK } from '../dispatch-tree-project.mjs';
import { WORKER_CHECK, DEFAULT_WRITER_CAP } from '../dispatch-worker.mjs';
import { BUNDLE_CHECK, SPEAKER_CHECK, STANDALONE_CHECK, WAIT_CHECK, WAIT_MAX_SECONDS, BRIEF_CHECK, GROUNDED_CHECK,GROUNDED_CLAUSE_MIN_RARE, GROUNDED_CLAUSE_RARE_SHARE, GROUNDED_CLAUSE_SCORE, GROUNDED_CLAUSE_SHARED, GROUNDED_MIN_SHARED, GROUNDED_MIN_TITLE, GROUNDED_MIN_WORD, GROUNDED_PER_OPTION, READY_CHECK, REASK_CHECK, IDS_CHECK, RECOMMENDED_MARKER, IDS_MIN_HITS, REASK_WINDOW_DAYS } from './question-checks.mjs';
import { BRIEF_MIN_WORDS, BRIEF_RULE } from './question-brief.mjs';
import { KEPT_SUMMARY_FIX } from './question-summary-kept.mjs';
import { SUMMARY_KEPT_CHECK, SUMMARY_ONLY_CHECK } from './question-checks.mjs';
import { SUMMARY_ONLY_RULE } from './question-summary-only.mjs';
import { STANDALONE_RULE } from './question-standalone.mjs';
import { RESTORE_TREE_FORM } from './delete-guidance.mjs';
import { PATH_RESTORE_CHECK } from '../dispatch-path-restore.mjs';
import { READONLY_ORDERS_CHECK } from '../dispatch-readonly-orders.mjs';
import { BASELINE_ROUTE } from './agent-gate-guide.mjs';
import { VENDOR_ROUTE } from './vendor-route.mjs';
import { READINESS_STANDARD } from './question-ready.mjs';

export const LADDER_CHECK = 'dispatch-ladder';
export const COLD_BUILD_CHECK = 'cold-worktree-build';
export const SHARED_TREE_CHECK = 'shared-tree-dispatch';
export const RECOMMENDATION_CHECK = 'question-recommendation';
export const PROSE_ASK_CHECK = 'prose-ask';
export const SOURCE_SHELL_CHECK = 'source-shell-write';
export const CLEAN_ROOM_CHECK = 'clean-room';
const CLEAN_ROOM_WANTS = 'no dispatch is refused: a brief for clean-room work carries the tag, and clean-room-gate then holds that agent to it at every Bash, PowerShell, Read and Grep call (KIT-T2444)';

const CHECK_COLUMN = 30;
/** BASELINE_ROUTE's heading and its two read-only ways; the rest is about who may stash. */
const BASELINE_READS = 3;
const TAG_COLUMN = 60;
const T = TOKENS;
export const REPLY_DRY_RUN = 'q gates reply --draft <reply.txt> [--transcript <file>]';
export const AGENT_DRY_RUN = 'q gates agent --draft <file.json>';
const PROSE_ASK_WANTS = 'no closing reply says or implies that work waits on the maintainer ("waiting on you", "your call", "up to you", "open for Chris", "which one is it", "want me to", "let me know" ...) or closes on a question that offers named options (A/B/C, numbered, a stated pick) or opens "Which ...?", or carries a rollup heading with list items under it ("Waiting on you:", "Needs your decision:", "Decisions for you:"; each item is a decision for the questionnaire), unless a questionnaire reached him the same turn (Stop gate prose-ask, GG-D088): the block names the phrase and files a process-failure ticket; quoted words, code and past-tense descriptions pass';
export const SUBAGENT_CLAIM_RULE = "a subagent's claim is verified in source (a file:line read) before it becomes a question to the maintainer (KIT-T1215)";

export const GATES = {
  agent: {
    title: 'Agent / Task dispatch',
    hooks: [`dry run: ${AGENT_DRY_RUN} ({ "description", "prompt", "model", "subagent_type" }, optional "difficulty" fields), every check below at once with the paste-ready difficulty tag and a SKELETON of the tags each failing check needs, nothing registered or queued; a refused call is saved as a draft file the refusal names`, 'dispatch-label (every repo)', 'dispatch-guard (adopted repos)'],
    reminder: SUBAGENT_CLAIM_RULE,
    checks: [
      { check: LABEL_CHECK, wants: LABEL_REQUIREMENTS.map((r) => `${r.part}: ${r.wants}`), tokens: [] },
      { check: LADDER_CHECK, wants: ["a model resolvable to a known family: pass model:'sonnet' | 'opus' | 'haiku' on every call; a model-less call that would inherit a fable session is refused"], tokens: [T.allowFable] },
      { check: JOB_CHECK, wants: ["a job: [job: <id>] in the prompt or description (kit agents carry no default job); a model outside the job row's families needs the override tag or a difficulty assessment that gives that family"], tokens: [T.job, T.modelOverride], digest: [T.job, T.modelOverride] },
      { check: DIFFICULTY_CHECK, wants: ['a difficulty assessment on every brief (KIT-T1414): six fields scored 0-2, the sum names the tier and the tier the family; the model must be that family (or the override tag); a brief with four or more systems and an over-200k context, or two or more listed concerns, is split first; refused only in sessions begun after the check took effect, a warning before', ...acceptedValueLines()], tokens: [T.difficulty, T.modelOverride], digest: [T.difficulty], digestNote: `${tierBands()} (the sum's band; no other tier word)` },
      { check: STALE_TABLE_CHECK, wants: ['no dispatch while a capability table row is older than dispatch.refresh_days (a reminder prints from 2 days before, at a dispatch and on the next prompt); the weekly reassessment is exempt: [job: research], the tag on today\'s local date, a brief naming research/models-capability-<that date>.md, [paths:] entries each beginning research/ or .ai/decisions/ (a bare .ai/decisions fails) or being .ai/config.yml or .ai/model-lineup.json; the block prints the tags for today and the steps in order (the note first: model-refresh refuses without it)'], tokens: [T.modelRefresh], digest: [{ form: '[model-refresh: <today>]' }] },
      { check: ESCALATION_CHECK, wants: ['a job no dearer than the default of the ticket type the brief names'], tokens: [T.escalate] },
      { check: COLD_BUILD_CHECK, wants: ['no worktree, clone or second checkout: one checkout, on main'], tokens: [T.maintainerWorktree] },
      { check: SHARED_TREE_CHECK, wants: ['any number of writers share a checkout (KIT-T1114); a writer dispatched while another is in flight there declares [paths:] (alone it needs none), and is refused only when its paths overlap an in-flight writer\'s', 'two things are guarded at write time, per file and per build: one file, one writer; no write into the files a running build compiles', 'research agents are read-only types or carry the read-only tag'], tokens: [T.paths, T.pathsUnknown, T.readOnly, T.tree, T.maintainerParallel] },
      { check: TREE_PROJECT_CHECK, wants: ['a [tree:] that is another registered project\'s checkout needs a brief that cites a ticket of that project (a checkout inside the session\'s own is never judged)'], tokens: [T.tree, T.maintainerTree] },
      { check: HOLDER_CHECK, wants: ['other live sessions are normal in any checkout (KIT-D155, KIT-T1114): a writer\'s declared [paths:] or an edit is refused only when it touches a file another live session or agent changed and has not committed, or the crate a running build of another writer compiles'], tokens: [T.paths, T.readOnly, T.maintainerParallel] },
      { check: BROKER_OWNED_CHECK, wants: ['a writer-capable agent never edits a lane a broker daemon owns: use the read-only patch-worker, or declare paths in another lane'], tokens: [T.paths, T.maintainerParallel] },
      { check: WORKER_CHECK, wants: [`at most ${DEFAULT_WRITER_CAP} live patch workers (broker.writer_cap) and declared, non-overlapping paths`], tokens: [T.paths, T.pathsUnknown, T.maintainerParallel] },
      { check: LESSONS_CHECK, wants: ['rendering, performance, asset or streaming work cites the framework lessons ledger ids it checked'], tokens: [T.lessonsChecked] },
      { check: CONFORMANCE_CHECK, wants: ['the same work names the framework conformance test in the brief'], tokens: [T.conformanceNotAffected] },
      { check: BACKGROUND_RUN_CHECK, wants: ['a brief never tells an agent to run `cargo run` or `cargo test` in the background, nor to "start it in the background", without naming the built exe: build in the foreground, start `target/debug/<name>.exe` in the background, end the turn (docs/wait-rule.md)'], tokens: [] },
      { check: PATH_RESTORE_CHECK, wants: [`a brief that has an agent look at an older revision of a directory (a bisect) names the kit verb restore-tree, never raw git: \`git checkout <rev> -- <dir>\` and \`git restore --source=<rev>\` leave the files the revision lacks as untracked strays no subagent may delete. ${RESTORE_TREE_FORM}; it refuses, changing nothing, when an uncommitted change would be lost`], tokens: [] },
      { check: READONLY_ORDERS_CHECK, wants: ['a brief that orders cargo, `builds --run`, `restore-tree` or a test run goes to a writer-capable type (implementer, perf-tuner), never to analyst, analyst-max, researcher or code-reviewer: those carry no build tool and refuse the order; a clause that forbids the run, cites it as evidence or says another agent runs it passes'], tokens: [] },
      { check: TESTS_CHECK, wants: ['in a Cargo workspace a targeted test (one named test or test file) needs no tag, and a brief orders no whole suite as a routine step ("re-run the suite", "run the tests", an unscoped `cargo test`): anything the change touched is tested before its commit by name, and the full suite is the daily run on a quiet machine, never a commit or push step (KIT-D195); in a repo that uses rapid-game a targeted test (one named test or test file) needs no tag and a brief that orders a whole suite carries [tests-signoff: <his words>] (RDG-D065), the [tests:] reasons do not pass there'], tokens: [T.tests, T.testsNone, T.testsSignoff] },
      { check: UI_CHECK, wants: ['UI sizing or layout work goes to claude-kit:rg-ui-engineer or names the framework mechanism it reuses'], tokens: [T.uiFrameworkChecked] },
      { check: SEEDS_CHECK, wants: [`a brief that sends a procedural asset for critique or review names at least ${MIN_SEEDS} seeds or the spread it covers (seeds 0-11, a census, every seed), or says why the asset is not procedural`], tokens: [T.notProcedural] },
      { check: BRIEF_GROUNDED_CHECK, wants: ['a feature or request ticket brief quotes the maintainer; a variant also names what it reuses'], tokens: [T.maintainerWords, T.reuses] },
      { check: PRIOR_WORK_CHECK, wants: ['a build or fix brief (a job that writes code; a read-only brief is exempt) into a checkout that holds untracked source files or stashes under its [paths:] (every path when it declares none; submodules included) names what it read of them: untracked files are earlier work, possibly a switched-off feature, never another writer\'s to leave alone while the rule is built again (KIT-T1553); the block lists each with its age'], tokens: [T.priorWorkChecked] },
      { check: RULINGS_CHECK, wants: ['a design or plan brief (job plan, or an analyst or researcher briefed with design words) cites the inbox search for maintainer rulings while the inbox holds un-triaged notes'], tokens: [T.rulingsChecked] },
      { check: FRAMEWORK_CHECK, wants: ['in a repo that uses a framework with a crate index (rapid-game: docs/CRATES.md), a plan or design brief, and a brief for a job that writes code (a read-only brief is exempt) whose text mentions kerb, curb, edge, border, marking, stripe, path, road, junction, surface, ground or mesh, names the indexed crates it read for each mechanism it proposes (at least one crate that exists in the index; find it with q code <word> --path rapid-game/docs/CRATES.md -i), or says none apply and why (KIT-T1716)'], tokens: [T.frameworkChecked] },
      { check: DECISIONS_CHECK, wants: ['a plan or design brief, and every analyst-max or perf-tuner brief, is matched against the recorded decisions (the project store and each framework store): the brief\'s central words (the most frequent, rarest stems, tags cut) are compared with each decision\'s title, and a decision with 4+ title words among them must be named by id in the brief or in a [rulings-checked: ...] tag, with what it is in plain words (at most 3 are listed per dispatch); the block lists each decision (id, title, the words); "none apply" clears no decision it does not name (KIT-T1458)'], tokens: [T.rulingsChecked] },
      { check: FIXED_LOOK_CHECK, wants: ['in a project whose .ai/config.yml lists fixed_looks (`- <decision id>: path, path`), a writer brief whose [paths:] touch a listed file names that decision, says what the fixed look is and that the agent keeps it (KIT-D237)'], tokens: [] },
      { check: HANDOFF_CHECK, wants: ['a dispatch that replaces an agent flagged for waste waits until that agent wrote its Handoff block in the ticket Notes'], tokens: [T.handoffWaived, T.writeHandoff] },
      { check: CLEAN_ROOM_CHECK, wants: [CLEAN_ROOM_WANTS], tokens: [T.cleanRoom] },
    ],
  },
  plan: {
    title: 'ExitPlanMode',
    hooks: ['plan-exit-gate (adopted repos)'],
    checks: [
      { check: FRAMEWORK_CHECK, wants: ['the plan text, in a repo that uses a framework with a crate index (rapid-game: docs/CRATES.md), names the indexed crates read for each mechanism the plan proposes, or says none apply and why'], tokens: [T.frameworkChecked] },
    ],
  },
  question: {
    title: 'AskUserQuestion / request_user_input',
    hooks: ['question-gates (one hook run: refuses ONCE with every failing check below, each with its fix; dry run: q gates question --draft <file.json>, the same checks on a draft { "summary": "<text above the call>", "questions": [...] }; a pass keeps the summary and the call with the same questions shows it to Chris above the dialog, so dry-run every questionnaire first; a refused draft gets <draft>.fixed.json with the recommendation moves made, a refused call is saved as a draft file the refusal names)', 'question-gate', 'reask-gate', 'ids-described-gate', 'question-grounded-gate', 'question-wait-gate', 'question-bundle-gate', 'speaker-names-gate', 'question-standalone-gate', 'question-brief-gate (readiness)', 'question-brief-audit (after the call)', 'prose-ask-gate (Stop: a prose ask without a questionnaire)'],
    reminder: SUBAGENT_CLAIM_RULE,
    checks: [
      { check: RECOMMENDATION_CHECK, wants: [`every question marks its recommended option on the LABEL with ${RECOMMENDED_MARKER} as the prefix (a suffix for request_user_input), and a single-select recommendation is the first option; the description never carries it`], tokens: [] },
      { check: REASK_CHECK, wants: [`no question another session asked and left unresolved within ${REASK_WINDOW_DAYS} days`], tokens: [T.reAsk] },
      { check: IDS_CHECK, wants: [`a ticket, decision or question id comes with at least ${IDS_MIN_HITS} distinctive words of its title`], tokens: [] },
      { check: GROUNDED_CHECK, wants: [`an option label is matched (words of ${GROUNDED_MIN_WORD}+ letters, stems, stopwords dropped) against the project's decisions and open tickets; a document sharing ${GROUNDED_MIN_SHARED}+ stems with the label, ${GROUNDED_MIN_TITLE}+ in its title (best ${GROUNDED_PER_OPTION} per option), must be cited by id with what it is in plain words, in the question text or an option description (the same-reply summary is unreadable before the call). Fails open on a store error.`, 'dry run before the call, with the gate\'s own matcher: q gates question --check "<label>" ["<label>" ...] prints per label the decisions and open tickets it matches (id and title)', `the question text, header and option descriptions are matched the same way against each decision's Decision clauses (numbered (1)..(n), or sentences); each stem is weighted by its rarity over all decision clauses of the store; a clause sharing ${GROUNDED_CLAUSE_SHARED}+ stems with the text, at least ${GROUNDED_CLAUSE_MIN_RARE} of them rare (in no more than ${GROUNDED_CLAUSE_RARE_SHARE * 100}% of the clauses; generic engineering words such as check, run, work, time, usage never count) and the weights summing to ${GROUNDED_CLAUSE_SCORE}+, is a restatement of a ruled point: the block names the decision id, quotes the clause and lists the matched rare stems with the score, and passes once the id is cited in the question text or the tag below is added`, 'dry run of the clause rule: q gates question --check-text "<question text>" ["<question text>" ...] prints the decisions and clauses it matches with the score and rare stems of each', 'what never matches (KIT-T1451): a decision another decision supersedes or one retired by status, the text of an [options-checked: ...] tag; a long question is judged sentence by sentence and a restatement also shares a run of 3+ consecutive words with the clause; an [options-checked: ...] tag clears the option-label matches but a clause match only for a decision whose id the tag (or the question) names, so a blanket "no other recorded decision applies" clears nothing (KIT-T1457); the decision-gate (KIT-T744) is context, never a block, for a decision the question names by id or governs through that tag, and blocks only a sentence that repeats the title\'s run of words'], tokens: [T.optionsChecked, T.optionsCheckedIds] },
      { check: WAIT_CHECK, wants: [`a (Recommended) option never offers to accept, keep or live with a wait over ${WAIT_MAX_SECONDS} seconds ("about 3 minutes", "180 s", "a minute and a half") unless the question carries the tag below naming the maintainer's recorded time budget, or why none applies (KIT-T1480). Judged: the label and description of each recommended option (blocked before the call); the summary above the call (the dry run's summary field, and reported by the after-the-call audit, because the same-reply summary is unreadable before the call). An option that cuts the wait, a wait of ${WAIT_MAX_SECONDS} seconds or less, milliseconds, and an option that is not recommended pass`], tokens: [T.waitChecked] },
      { check: BUNDLE_CHECK, wants: ['an option label that bundles several decisions ("Accept all four", "Accept all", "All of the above", "All 3") lists its parts: the option description gives one part per semicolon (at least two, and as many as the label says), or "all of the above" stands for the other options; fewer blocks before the call (RDG-D176, KIT-T1515). The summary above the call names each part (judged by the dry run\'s summary field and the after-the-call audit, which blocks the Stop backstop, because the same-reply summary is unreadable before the call). Advisory only: a term of art (a `code span`, or a word the project\'s decisions use but few of them) that no sentence of the summary mentions is reported as a warning; define each term with a project example and state each option\'s effect and cost'], tokens: [T.bundleChecked] },
      { check: SPEAKER_CHECK, wants: ['in a project whose store holds the speaker-names decision (RDG-D177: found by its id or a title saying "name the speakers"), the question text, option labels and option descriptions name the parties "Chris" and "Claude", never you, your, yours, I, my, me, we, our or us (KIT-T1624); the block names each word and its sentence. Words in double quotes, `code` and gate tags pass; the summary above the call and ordinary replies are not judged'], tokens: [] },
      { check: STANDALONE_CHECK, wants: [`${STANDALONE_RULE}; judged before the call on the questionnaire alone, and the dry run shows it`], tokens: [] },
      { check: 'quiet-hours', wants: ['no questionnaire between quiet_hours in .ai/config.yml (default 23:00 to 09:00 local time, RDG-D277): do the work that needs no feedback, decide reversible choices and record them, park the rest; a question only he can answer in an emergency carries the tag, unless quiet_hours_emergency is false'], tokens: [T.emergency] },
      { check: SUMMARY_KEPT_CHECK, wants: [`before the call: a summary of at least ${BRIEF_MIN_WORDS} words kept by a dry run for the SAME questions (KIT-T2034): ${KEPT_SUMMARY_FIX}. The hook shows that kept summary to Chris above the dialog, so he sees it whatever Claude Code stores of the prose above the call; a call with none kept is refused. The kept summary lasts 60 minutes; changing a question line or option label needs a new dry run`], tokens: [] },
      { check: SUMMARY_ONLY_CHECK, wants: [`${SUMMARY_ONLY_RULE}; the dry run and the live call refuse a kept summary that reports a refusal, a slip, a triage verdict, a kit bug filed or a landing receipt, and the audit after the call reports such text above it`], tokens: [] },
      { check: BRIEF_CHECK, wants: [`summary first, then the questionnaire (KIT-D153): ${BRIEF_RULE}. Only text or narration between the last tool call (or answer) and this call counts: a summary earlier in the turn, before other tool calls, does not; no wording or labels are required. The summary block lives ONLY above the call (RDG-D145, KIT-D173): no question embeds or repeats it (each question still names what it decides and each option its effect on an example, KIT-D182). Judged AFTER the call by a PostToolUse audit (Stop is the backstop): a summary that is missing, under the bar, or stored only as a narration copy is a process failure (KIT-D182): it is filed in the kit store and reported to you. Missing or short: re-ask with the summary as reply text. Narration copy only: Claude Code can store prose written above a tool call as a short narration rewrite whatever the writer meant (KIT-T1747), so restate the whole summary in the turn's closing reply (a message with no tool call, stored whole) and say whether his answer still holds.`], tokens: [] },
      { check: READY_CHECK, wants: READINESS_STANDARD, tokens: [] },
      { check: PROSE_ASK_CHECK, wants: [PROSE_ASK_WANTS], tokens: [] },
    ],
  },
  source: {
    title: 'Bash / PowerShell call that changes source',
    hooks: ['destructive-gate (before the call)', 'hand-write-detect (after the call)'],
    checks: [
      { check: SOURCE_SHELL_CHECK, wants: [
        'source changes through Edit and Write, which run the pre-write checks; a shell command is not read to find what it writes (KIT-D219)',
        'before the call (check-id destructive-command) only these are refused, and only when running one would lose something or git cannot say what: git reset --hard; git clean -f; git checkout or git restore over uncommitted files; git stash drop or clear; a forced push; a recursive delete of files git cannot bring back (build output, temp and scratch folders pass). The block names what would be lost and the safe way',
        'after the call (check-id source-shell-write) the files that changed are compared: a hand-authored source file the command created, changed or deleted is reported however it was written, and commit-gate refuses a commit holding it until Edit or Write saves it again; git, cargo and other build tools, formatters and kit verbs pass',
        'moving EXISTING lines between files (a file split) is the kit verb move-lines, not a script: move-lines <source> <ranges>=<dest> [<ranges>=<dest> ...] [--append] [--dry-run]; it moves the lines verbatim, refuses a result over the hard file-length limit and proves the move with an empty sorted line diff',
        `looking at an older revision of a directory (a bisect) is the kit verb restore-tree, never \`git checkout <rev> -- <dir>\` (it leaves strays no shell delete may remove): ${RESTORE_TREE_FORM}; it writes and removes only files git knows, refuses when an uncommitted change would be lost, and the hand-write check reads it as git restoring committed content`,
        'landing a BACKED-UP patch and its untracked files onto main (a framework reconciliation) is the kit verb land-patch, never `git apply` or `cp`: land-patch <patch> --include <pattern> [<pattern> ...] [--untracked-from <dir>] [--dry-run]; it checks the sha256 of every file against the backup manifest.txt, applies `git apply --3way` for the included paths only, copies the matching untracked files without overwriting, prints every conflict, and leaves a landing record so the hand-write check blames nothing',
        'add the includes or imports of a new file afterwards with Edit, which judges it',
        BASELINE_ROUTE.slice(0, BASELINE_READS).map((line) => line.trim()).join(' '),
        VENDOR_ROUTE.join(' '),
      ], tokens: [] },
    ],
  },
  reply: {
    title: 'Closing reply of a turn (Stop)',
    hooks: [`dry run: ${REPLY_DRY_RUN}, every check below on a draft reply at once, each failure with its fix, nothing filed`, 'prose-ask-gate', 'land-alert', 'flush', 'request-gate', 'open-fault-dispatch', 'bare-id-gate (warns)', 'red-test-dispatch', 'process-failure-dispatch'],
    checks: [
      { check: PROSE_ASK_CHECK, wants: [PROSE_ASK_WANTS], tokens: [] },
      { check: 'landing-alert', wants: ['a turn that landed a commit names it (its sha, or "landed" / "pushed") and says what the maintainer can try as a user ("To try: ..." or "[no-test: <reason>]"); "[no-alert: <reason>]" suppresses the check'], tokens: [] },
      { check: 'session-flush', wants: ['a turn that landed work (a commit, a decision, note or question) updates the SESSION anchor the same turn: t session "<state + next steps>"; a maintainer ruling captured this turn is promoted with t decide --from'], tokens: [] },
      { check: 'request-capture', wants: ['a maintainer message that reads as a request is routed the same turn (cap, a ticket, a decision, a dispatch carrying his words) or the reply carries "[no-capture: <reason>]"'], tokens: [] },
      { check: 'open-fault-dispatch', wants: ['a reply naming open faults or failing tests ends with an agent working them, a resumed agent, or a questionnaire'], tokens: [] },
    ],
  },
};

export const gateNames = () => Object.keys(GATES);

function projectWants(check, root) {
  if (check !== CONFORMANCE_CHECK || !root) return [];
  const names = conformanceTestsFor(root).map((n) => `\`${n}\``);
  return names.length ? [`in this project: name ${names.length > 1 ? 'one of ' : ''}${names.join(', ')} in the brief (the exact string the check matches)`] : [];
}

function checkLines({ check, wants, tokens }, root) {
  const [first, ...rest] = [...wants, ...projectWants(check, root)];
  const indent = ' '.repeat(CHECK_COLUMN);
  return [
    `  ${check}`.padEnd(CHECK_COLUMN) + first,
    ...rest.map((line) => `${indent}${line}`),
    ...tokens.map((t) => `${indent}tag: ${t.form}`),
  ];
}

const DIGEST_WIDTH = 128;
const MODEL_HINT = /pass (model:[^;]*?) on every call/;
const PLACEHOLDER = /<([^<>]*)>/g;
const DIGEST_PLACEHOLDER_WORDS = 3;
const DANGLING_JOINER = /(?:,|\s+or)$/;

// A digest placeholder keeps its first few words (`<stashes, untracked files …>`); `q gates <name>` prints the whole form.
const digestForm = (form) => form.replace(PLACEHOLDER, (whole, text) => {
  const words = text.split(' ');
  return words.length > DIGEST_PLACEHOLDER_WORDS ? `<${words.slice(0, DIGEST_PLACEHOLDER_WORDS).join(' ').replace(DANGLING_JOINER, '')} …>` : whole;
});

// Entries after `head`, each in the first line with room (first fit), joined by "; ", so a short entry fills a gap a long
// one left; every line but the last ends with ";".
function packEntries(head, entries, width, indent) {
  const lines = [{ text: head, filled: false }];
  for (const e of entries) {
    const line = lines.find((l) => `${l.text}${l.filled ? '; ' : ' '}${e};`.length <= width);
    if (line) { line.text = `${line.text}${line.filled ? '; ' : ' '}${e}`; line.filled = true; } else lines.push({ text: `${indent}${e}`, filled: true });
  }
  return lines.map((l, i) => (i < lines.length - 1 ? `${l.text};` : l.text));
}

// One entry per distinct first tag form, as `check/check: form` for the checks that take it; the ladder entry also names the
// model parameter; a check's `digestNote` (the difficulty tier words) follows its form as an entry of its own.
function digestEntries(gate) {
  const byForm = new Map();
  for (const { check, wants, tokens, digest, digestNote } of gate.checks) {
    if (!tokens.length) continue;
    const model = check === LADDER_CHECK ? (MODEL_HINT.exec(wants[0]) || [])[1] : null;
    const form = `${model ? `${model} or ` : ''}${(digest || [tokens[0]]).map((t) => digestForm(t.form)).join(' or ')}`;
    byForm.set(form, [...(byForm.get(form) || []), check]);
    if (digestNote) byForm.set(digestNote, [`${check} tiers`]);
  }
  return [...byForm].map(([form, checks]) => `${checks.join('/')}: ${form}`);
}

/**
 * The few lines orient prints at a compaction (KIT-T1053): per gated tool, the tag each check takes, derived from the gate
 * definitions above so it never drifts from them. `q gates <name>` prints the full requirements. An entry another gate already
 * printed is listed once, under the first gate that takes it, so the digest stays within its line budget.
 */
export function gateDigest(gates = GATES) {
  const shown = new Set();
  return [
    `GATE DIGEST (a tag listed once serves every gate taking it; read q gates ${Object.keys(gates).join('|')} before the first call):`,
    ...Object.entries(gates).flatMap(([name, gate]) => {
      const entries = digestEntries(gate).filter((e) => !shown.has(e) && shown.add(e));
      return entries.length ? packEntries(`${name}:`, entries, DIGEST_WIDTH, '  ') : [];
    }),
  ];
}

// The job tag names its ids from the capability table, so the id list is never a copy of the table.
const tagMeaning = (t) => (t === TOKENS.job ? `${t.meaning}; ids: ${jobIds().join(', ')}` : t.meaning);

export function gateText(name, { root } = {}) {
  const gate = GATES[name];
  if (!gate) return null;
  const tags = [...new Map(gate.checks.flatMap((c) => c.tokens).map((t) => [t.form, t])).values()];
  return [
    `GATE ${name}: ${gate.title}`,
    `hooks: ${gate.hooks.join(', ')}`,
    'A rejection lists every requirement that failed; satisfy all of them, then resend once. A block is satisfied, never routed around.',
    '',
    'REQUIREMENTS',
    ...gate.checks.flatMap((c) => checkLines(c, root)),
    ...(gate.reminder ? ['', `REMEMBER: ${gate.reminder}`] : []),
    ...(tags.length ? ['', 'ACCEPTED TAG FORMS (exact; in the prompt unless noted)', ...tags.map((t) => `  ${t.form}  `.padEnd(TAG_COLUMN) + tagMeaning(t))] : []),
    ...(name === 'agent' ? ['', ...jobsSection({ root })] : []),
    '',
  ].join('\n');
}

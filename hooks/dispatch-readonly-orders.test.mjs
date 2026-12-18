#!/usr/bin/env node
// dispatch-readonly-orders.test.mjs — the readonly-orders dispatch check (KIT-T1488): a brief that orders cargo, builds --run,
// restore-tree or a test run for analyst, analyst-max, researcher or code-reviewer is blocked and pointed at implementer or
// perf-tuner; a forbidding clause, an evidence citation, a run another agent makes and a writer-capable type pass.
// Run: node hooks/dispatch-readonly-orders.test.mjs

import { READONLY_ORDERS_CHECK, readOnlyOrders, readOnlyOrdersBlock, readOnlyWriteOrders } from './dispatch-readonly-orders.mjs';
import { expect, finish, makeRepo, run } from './dispatch-guard-harness.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const block = (type, prompt) => readOnlyOrdersBlock({ type, prompt, footer: `check ${READONLY_ORDERS_CHECK}` });

const ORDERS = [
  ['the incident bisect: restore-tree plus cargo runs', 'Bisect the test: restore-tree 1a2b3c4 crates/rg-townplan, then cargo run the probe for each state, then restore-tree --back crates/rg-townplan.'],
  ['a cargo test', 'Step 2: cargo test -p rg-flora --test walls.'],
  ['a cargo check', 'Verify with cargo check -p rg-flora.'],
  ['a builds --run', 'Start it with builds --run "cargo build" --out target/b.txt.'],
  ['run the tests', 'After reading the code, run the tests and report the failures.'],
  ['npm test', 'Then npm test in the app folder.'],
  ['a test file', 'Run node hooks/foo.test.mjs once.'],
  ['a run order beside a cited command', 'The log shows cargo test failed. Now run cargo test -p x and report.'],
  ['a run order beside a described command', 'Today cargo r builds these into the maintainer\'s game. Run cargo r and report what it builds.'],
  ['a run order whose command is followed by a verb', 'Run cargo test -p x prints nothing; read the output.'],
  ['an order to verify what a command builds', 'Check that cargo r builds these into the maintainer\'s game.'],
  ['an order to confirm a command passes', 'Confirm cargo test -p x passes on main.'],
  ['a run order in backticks', 'Run `cargo test -p x` and report the failures.'],
  ['a task named as a command', 'Your task is `cargo test -p x`.'],
  ['a run order after a named command', 'The editor is `cargo r editor`. Run `cargo test -p x` and report.'],
];
for (const [name, prompt] of ORDERS) {
  for (const type of ['claude-kit:analyst', 'claude-kit:analyst-max', 'claude-kit:researcher', 'claude-kit:code-reviewer', 'analyst']) {
    check(`blocks ${name} for ${type}`, block(type, prompt) !== null);
  }
}

const PASSING = [
  ['a forbidding clause', 'Do not run cargo, builds --run or restore-tree; read the code only.'],
  ['never run', 'You never run cargo test: the coordinator does.'],
  ['the evidence of an earlier run', 'The evidence: cargo test -p x failed 3 of 7 on the last run.'],
  ['a run another agent makes', 'The implementer runs cargo test -p x afterwards; you only review the diff.'],
  ['a run by the coordinator', 'Verification (run by the coordinator): cargo check -p x.'],
  ['a command already run', 'cargo test -p x was run on main and printed the failure below.'],
  ['a blockquote of command output', '> cargo test -p x\n> test result: FAILED. 3 passed; 4 failed\n\nExplain the failure from the source.'],
  ['a sentence with no command', 'Trace how the lane host caches its output and name the file that owns it.'],
  ['the word cargo as a noun', 'Trace the cargo manifest handling in the workspace loader.'],
  ['the incident: a sentence describing what cargo r builds', 'Today cargo r builds these into the maintainer\'s game.'],
  ['a described command with flags', 'cargo build -p road-generator --release produces the shipped exe.'],
  ['a described restore-tree', 'restore-tree puts the named folder back at an old commit.'],
  ['a command named as an identifier', 'Today: the demo\'s asset editor is `cargo r editor` (crate rdg-editor).'],
  ['the incident brief naming the launch command and forbidding builds', 'Today: the demo\'s asset editor is `cargo r editor` (crate rdg-editor). Never edit, build or run tests.'],
  ['a command named with a plural copula', 'The launch commands are `cargo r editor`.'],
];
for (const [name, prompt] of PASSING) check(`passes ${name} for analyst-max`, block('claude-kit:analyst-max', prompt) === null);

for (const type of ['claude-kit:implementer', 'claude-kit:perf-tuner', 'general-purpose', '(default)']) {
  check(`a writer-capable type ${type} is never judged`, block(type, ORDERS[0][1]) === null);
}

// KIT-T2123: an order to write a file or run a store verb
const WRITE_ORDERS = [
  ['the incident: a report file and t note', 'Diagnose the stall. Write your report to target/stall-report.md and run t note KIT-T2100 with the findings.'],
  ['t note alone', 'When done, run t note KIT-T1 "found it".'],
  ['t new', 'File the defect with t new bug "x" --project claude-kit.'],
  ['t decide', 'Record the ruling with t decide --file draft.md.'],
  ['t status', 'Then t status KIT-T5 review.'],
  ['cap bug', 'Capture each fault with cap bug "<what>" --project claude-kit.'],
  ['cap feature', 'cap feature "q: missing flag" --project claude-kit for each gap.'],
  ['the kit script form', 'Run node scripts/t.mjs note KIT-T1 "x" at the end.'],
  ['write the report to a path', 'Write the full report to D:/dev/reports/diag.md before you finish.'],
  ['save the findings to a file', 'Save your findings to notes/findings.txt.'],
  ['create a report file', 'Create a report file with the numbers.'],
  ['a write order beside a cited command', 'The log shows t note failed. Now write the analysis to out/analysis.md.'],
];
for (const [name, prompt] of WRITE_ORDERS) {
  for (const type of ['claude-kit:analyst', 'claude-kit:analyst-max', 'claude-kit:researcher', 'claude-kit:code-reviewer', 'researcher']) {
    check(`blocks a write order: ${name} for ${type}`, block(type, prompt) !== null);
  }
}

const WRITE_PASSING = [
  ['a forbidding clause', 'Do not write any file and never run t note or cap bug; return the report as your reply.'],
  ['the orchestrator files the report', 'Return the whole report in your final reply; the orchestrator files it with t note.'],
  ['the coordinator writes the file', 'The coordinator writes the report to target/diag.md after you reply.'],
  ['a describing sentence', 'The loader writes its cache to target/cache.json at start.'],
  ['a noun use of cap and t', 'The cap on the queue is 8; it can\'t note a second run.'],
  ['a blockquote of a command', '> t note KIT-T1 "x"\n\nExplain what that call does from the source.'],
  ['a sentence with no write order', 'Trace how the report generator builds its output and name the owner file.'],
  ['evidence of an earlier note', 'The evidence: t note KIT-T1 was run by the orchestrator and its text is below.'],
  ['read-only wording', 'You have no Write tool. Report in the reply only.'],
];
for (const [name, prompt] of WRITE_PASSING) check(`passes a write-free brief: ${name} for analyst-max`, block('claude-kit:analyst-max', prompt) === null);
for (const type of ['claude-kit:implementer', 'claude-kit:perf-tuner', 'general-purpose']) {
  check(`a writer-capable type ${type} may be ordered to write`, block(type, WRITE_ORDERS[0][1]) === null);
}
const writeText = block('claude-kit:analyst', WRITE_ORDERS[0][1]);
check('the write order is named in the block', /write your report to target\/stall-report\.md/.test(writeText) && /t note/.test(writeText));
check('the fix says the orchestrator files the report and cites the ticket', /orchestrator files the report/.test(writeText) && /KIT-T2123/.test(writeText));
check('a write-only brief gets no run-order text', !/KIT-T1488/.test(writeText));
check('a run-and-write brief gets both fixes', (() => { const t = block('analyst', 'Run cargo test -p x. Then t note KIT-T1 "done".'); return /KIT-T1488/.test(t) && /KIT-T2123/.test(t); })());
check('the scanner names a store verb and a file write', readOnlyWriteOrders(WRITE_ORDERS[0][1]).some((o) => o.startsWith('t note')) && readOnlyWriteOrders(WRITE_ORDERS[0][1]).some((o) => o.startsWith('write your report')));

const found = readOnlyOrders(ORDERS[0][1]);
check('the scanner names restore-tree and the cargo order', found.includes('restore-tree') && found.some((o) => o.startsWith('cargo run')));
const text = block('claude-kit:analyst-max', ORDERS[0][1]);
check('the block names the type, the writer types and the ticket', /claude-kit:analyst-max/.test(text) && /implementer or perf-tuner/.test(text) && /KIT-T1488/.test(text));
check('the block ends with the exclusion footer', text.endsWith(`check ${READONLY_ORDERS_CHECK}`));
check('an empty prompt is no brief to judge', block('analyst', '') === null && block('analyst', undefined) === null);

const dir = makeRepo();
const send = (type, prompt) => run(dir, { subagent_type: type, model: 'opus', prompt });
const flagged = (type, prompt) => { const r = send(type, prompt); return r.code === 2 && r.err.includes(`id: ${READONLY_ORDERS_CHECK}`) ? 2 : 0; };
expect('guard: analyst-max ordered to run cargo is blocked', flagged('claude-kit:analyst-max', 'Run cargo test -p x. [read-only: investigation]'), 2);
expect('guard: implementer given the same order is not blocked by this check', flagged('claude-kit:implementer', 'Run cargo test -p x. [read-only: investigation]'), 0);
expect('guard: analyst-max told not to run cargo is not blocked by this check', flagged('claude-kit:analyst-max', 'Do not run cargo. [read-only: investigation]'), 0);
expect('guard: analyst ordered to write a report file and run t note is blocked', flagged('claude-kit:analyst', 'Write your report to target/r.md and run t note KIT-T1. [read-only: investigation]'), 2);
expect('guard: analyst told the orchestrator files the report is not blocked by this check', flagged('claude-kit:analyst', 'Reply with the report; the orchestrator files it. [read-only: investigation]'), 0);

console.log(`\ndispatch-readonly-orders: ${passes} passed, ${fails} failed`);
if (fails) process.exit(1);
finish();

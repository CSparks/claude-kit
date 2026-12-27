#!/usr/bin/env node
// crate-check.test.mjs — the crate-check watch (KIT-T1211): a failed cargo check names the live writer whose uncommitted edit
// holds the failing file; a subagent that ends with an edited crate its last check did not cover, or covered and failed, is
// blocked once. Run: node hooks/crate-check.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, finish, gitTop } from '../dispatch-guard-harness.mjs';

process.env.CLAUDE_KIT_TURN_STATE = mkdtempSync(join(tmpdir(), 'cc-state-'));
process.env.CLAUDE_KIT_HOLDERS_DIR = mkdtempSync(join(tmpdir(), 'cc-holders-'));
const { cargoCompile, cargoCompiles, crateCheckArgs, outcomeOf, errorFiles } = await import('../lib/crate-checks.mjs');
const { claimFile } = await import('../lib/checkout-holder.mjs');
const { recordToolWrite } = await import('../lib/tool-writes.mjs');

const made = mkdtempSync(join(tmpdir(), 'cc-tree-'));
execFileSync('git', ['init', '-q'], { cwd: made });
const tree = gitTop(made);
mkdirSync(join(tree, '.ai'), { recursive: true });
const crate = join(tree, 'crates', 'a');
mkdirSync(join(crate, 'src'), { recursive: true });
writeFileSync(join(crate, 'Cargo.toml'), '[package]\nname = "a"\nversion = "0.1.0"\nedition = "2021"\n');
writeFileSync(join(crate, 'src', 'lib.rs'), 'pub fn f() {}\n');
const REL = 'crates/a/src/lib.rs';

const run = (payload) => spawnSync(process.execPath, [fileURLToPath(new URL('./crate-check.mjs', import.meta.url))], { cwd: tree, encoding: 'utf8', input: JSON.stringify({ session_id: 'S1', cwd: crate, ...payload }) });
const check = (agent, output, command = 'cargo check -p a') => run({ hook_event_name: 'PostToolUse', tool_name: 'Bash', ...(agent ? { agent_id: agent } : {}), tool_input: { command }, tool_response: { stdout: '', stderr: output } });
const stop = (agent, extra = {}) => run({ hook_event_name: 'SubagentStop', ...(agent ? { agent_id: agent } : {}), ...extra });
const FAILED_OUTPUT = `error[E0425]: cannot find value \`x\`\n --> ${REL}:1:15\n  |\nerror: could not compile \`a\``;

expect('crateCheckArgs: cargo check, with flags and an env prefix', crateCheckArgs('RUSTFLAGS=-Awarnings cargo check -q -p a')?.join(' ') === 'check -q -p a' ? 1 : 0, 1);
expect('crateCheckArgs: cargo build, clippy and the c alias', ['cargo build', 'cargo clippy -p a', 'cargo c', 'cd x && cargo.exe check'].every((c) => crateCheckArgs(c)) ? 1 : 0, 1);
expect('crateCheckArgs: cargo run and a non-cargo line are no check', ['cargo run', 'echo cargo check', 'git status'].some((c) => crateCheckArgs(c)) ? 1 : 0, 0);
expect('cargoCompile: a test run is a check of its packages without the test arguments or --no-run', cargoCompile('cargo test -p a --no-run -- --nocapture x')?.args.join(' ') === 'check -p a' && cargoCompile('cargo t -p a')?.compileOnly ? 1 : 0, 1);
expect('cargoCompile: check, build and clippy fail on any error', ['cargo check -p a', 'cargo build', 'cargo clippy'].every((c) => cargoCompile(c)?.compileOnly === false) ? 1 : 0, 1);
expect('outcomeOf: an error line or could not compile is a failure; a finished line is not', outcomeOf(FAILED_OUTPUT).failed && !outcomeOf('    Finished `dev` profile in 2s').failed ? 1 : 0, 1);
const TEST_FAILED = 'running 1 test\ntest t ... FAILED\nerror: test failed, to rerun pass `-p a --lib`';
expect('outcomeOf: a failing test of a compiled crate is no compile failure; a compile error in a test run is', !outcomeOf(TEST_FAILED, { compileOnly: true }).failed && outcomeOf(FAILED_OUTPUT, { compileOnly: true }).failed && outcomeOf(TEST_FAILED).failed ? 1 : 0, 1);
expect('errorFiles resolves a --> path against the working directory or an ancestor', errorFiles(FAILED_OUTPUT, crate).map((f) => f.replace(/\\/g, '/')).join() === `${tree.replace(/\\/g, '/')}/${REL}` ? 1 : 0, 1);

claimFile({ tree, session: 'S1', agent: 'agentCulprit', label: 'roads agent', rel: REL, head: 'h' });
const blamed = check('agentVictim', FAILED_OUTPUT);
expect('a failed check in a file another live writer claims names that writer and the file', blamed.status === 2 && /agentCulprit/.test(blamed.stderr) && /lib\.rs/.test(blamed.stderr) && /crate-check/.test(blamed.stderr) ? 1 : 0, 1);
expect('control: the claimant\'s own failed check is not blamed on another writer', check('agentCulprit', FAILED_OUTPUT).status, 0);
expect('control: a passing check names nobody', check('agentVictim', '    Finished `dev` profile in 2s').status, 0);
expect('control: a failure in a file no one claims names nobody', check('agentVictim', FAILED_OUTPUT.replace(REL, 'crates/a/Cargo.toml')).status, 0);
expect('control: a command that is no cargo check records and names nothing', check('agentVictim', FAILED_OUTPUT, 'cargo run -p a').status, 0);

const at = (offsetMs) => Date.now() + offsetMs;
recordToolWrite(tree, REL, 'hash-1', at(-5000), 'S1|agentEditor');
const nudged = stop('agentEditor');
expect('a subagent that edited a crate and ran no check is blocked at stop, naming the crate', nudged.status === 2 && /crates\/a/.test(nudged.stderr) && /no cargo check after your last edit/.test(nudged.stderr) ? 1 : 0, 1);
expect('control: the nudge is once: a stop already continued passes', stop('agentEditor', { stop_hook_active: true }).status, 0);
expect('control: the main thread is never nudged', stop('').status, 0);
expect('control: an agent that edited nothing passes', stop('agentIdle').status, 0);

check('agentEditor', '    Finished `dev` profile in 2s');
expect('after a passing check of the crate it edited, the stop passes', stop('agentEditor').status, 0);

recordToolWrite(tree, REL, 'hash-2', at(2000), 'S1|agentEditor');
expect('an edit after the passing check is unverified again', stop('agentEditor').status, 2);

recordToolWrite(tree, REL, 'hash-3', at(-4000), 'S1|agentFails');
check('agentFails', FAILED_OUTPUT);
const afterFail = stop('agentFails');
expect('an agent whose last covering check failed is blocked and told it failed', afterFail.status === 2 && /FAILED/.test(afterFail.stderr) ? 1 : 0, 1);

recordToolWrite(tree, REL, 'hash-4', at(-3000), 'S1|agentTester');
expect('control: an edit of an uncommitted file no check covers is unverified', stop('agentTester').status, 2);
check('agentTester', 'test result: ok. 1 passed', 'cargo test -p a');
expect('a passing cargo test of the crate covers the edit', stop('agentTester').status, 0);
recordToolWrite(tree, REL, 'hash-5', at(-1000), 'S1|agentTester');
check('agentTester', TEST_FAILED, 'cargo test -p a');
expect('a test run whose tests failed but compiled covers the edit', stop('agentTester').status, 0);

recordToolWrite(tree, REL, 'hash-6', at(-2000), 'S1|agentCommitter');
expect('control: the edit is unverified while its file is uncommitted', stop('agentCommitter').status, 2);
execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', 'add', '--', REL], { cwd: tree });
execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-q', '-m', 'land the edit', '--', REL], { cwd: tree });
expect('an edit a commit landed is no longer unverified', stop('agentCommitter').status, 0);

// KIT-T1663: the incident line, two crates checked behind `timeout` wrappers in one call, the second after a `cd`.
const crateB = join(tree, 'crates', 'b');
mkdirSync(join(crateB, 'src'), { recursive: true });
writeFileSync(join(crateB, 'Cargo.toml'), '[package]\nname = "b"\nversion = "0.1.0"\nedition = "2021"\n');
writeFileSync(join(crateB, 'src', 'lib.rs'), 'pub fn g() {}\n');
writeFileSync(join(crate, 'src', 'lib.rs'), 'pub fn f() { }\n');
const TWO = 'timeout 165 cargo check -p a --tests 2>&1 | grep -E "^error|Finished" | head -5; cd ../b && timeout 100 cargo check -p b --tests 2>&1 | grep -E "^error|Finished" | head -5';
expect('KIT-T1663: cargoCompiles finds both checks past their timeout wrappers, with their segment indexes',
  cargoCompiles(TWO).map((c) => `${c.args.join(' ')}@${c.at}`).join(', ') === 'check -p a --tests@0, check -p b --tests@4' ? 1 : 0, 1);
expect('KIT-T1663 control: a wrapper before a non-cargo program is no check', cargoCompiles('timeout 60 node x.mjs check').length, 0);
recordToolWrite(tree, REL, 'hash-7', at(-3000), 'S1|agentSliver');
recordToolWrite(tree, 'crates/b/src/lib.rs', 'hash-8', at(-3000), 'S1|agentSliver');
expect('KIT-T1663 control: both edited crates are unverified before any check', stop('agentSliver').status, 2);
check('agentSliver', '    Finished `dev` profile in 2s\n    Finished `dev` profile in 1s', 'timeout 165 cargo check -p a --tests 2>&1 | grep -E "^error|Finished" | head -5');
const onlyA = stop('agentSliver');
expect('KIT-T1663 control: a passing check of crate a alone leaves crate b blocked, named', onlyA.status === 2 && /crates\/b/.test(onlyA.stderr) && !/crates\/a:/.test(onlyA.stderr) ? 1 : 0, 1, onlyA.stderr);
check('agentSliver', '    Finished `dev` profile in 2s\n    Finished `dev` profile in 1s', TWO);
expect('KIT-T1663: one passing call checking both crates behind timeout wrappers credits both', stop('agentSliver').status, 0);
recordToolWrite(tree, 'crates/b/src/lib.rs', 'hash-9', at(2000), 'S1|agentSliver');
check('agentSliver', FAILED_OUTPUT.replace(REL, 'crates/b/src/lib.rs'), TWO);
const failedTwo = stop('agentSliver');
expect('KIT-T1663 control: a failure anywhere in the two-check call credits neither crate', failedTwo.status === 2 && /crates\/a/.test(failedTwo.stderr) && /crates\/b/.test(failedTwo.stderr) ? 1 : 0, 1, failedTwo.stderr);

// KIT-T1663: a `builds --run` the writer reads with `builds --result <id>` credits its crates from the run's record.
const runsDir = join(tree, 'target', 'broker', 'runs');
mkdirSync(runsDir, { recursive: true });
const iso = (offsetMs) => new Date(Date.now() + offsetMs).toISOString();
const run_ = (id, fields) => writeFileSync(join(runsDir, `${id}.json`), JSON.stringify({ id, cwd: crate, root: tree, out: join(tree, 'target', `${id}.txt`), status: 'ended', exit: 0, startedAt: iso(-2000), endedAt: iso(-1000), command: 'cargo check -p a --tests', ...fields }));
const readResult = (agent, id) => check(agent, `run ${id}: ended`, `builds --result ${id} 2>&1 | head -3`);
recordToolWrite(tree, REL, 'hash-10', at(-3000), 'S1|agentRunner');
run_('run-20261130000000-good', {});
expect('KIT-T1663 control: a green run nobody read with builds --result credits nothing', stop('agentRunner').status, 2);
readResult('agentRunner', 'run-20261130000000-good');
expect('KIT-T1663: builds --result of an ended exit-0 run of cargo check -p a --tests credits crate a', stop('agentRunner').status, 0);
const redEditAt = at(-3000);
recordToolWrite(tree, REL, 'hash-11', redEditAt, 'S1|agentRed');
run_('run-20261130000000-red1', { exit: 101 });
readResult('agentRed', 'run-20261130000000-red1');
expect('KIT-T1663 control: a red run result credits nothing', stop('agentRed').status, 2);
run_('run-20261130000000-pipe', { command: 'cargo check -p a --tests; tail -5 x.txt' });
readResult('agentRed', 'run-20261130000000-pipe');
expect('KIT-T1663 control: exit 0 of a cargo check joined by ; to another command credits nothing (the exit is the last command\'s)', stop('agentRed').status, 2);
run_('run-20261130000000-slow', { status: 'running', exit: undefined });
readResult('agentRed', 'run-20261130000000-slow');
expect('KIT-T1663 control: a run still running credits nothing', stop('agentRed').status, 2);
run_('run-20261130000000-old1', { startedAt: new Date(redEditAt - 3000).toISOString() });
readResult('agentRed', 'run-20261130000000-old1');
expect('KIT-T1663 control: a green run that started before the edit credits nothing', stop('agentRed').status, 2);
run_('run-20261130000000-chain', { command: 'cd . && cargo check -p a --tests && cargo test -p a --no-run' });
readResult('agentRed', 'run-20261130000000-chain');
expect('KIT-T1663: a green run of checks joined by && credits the crate', stop('agentRed').status, 0);


// KIT-T1672: a failure is pinned only on the crates its error diagnostics name; warnings and a compiler that died name none.
const { packageCrates, readBroken } = await import('../lib/broken-crates.mjs');
const REL_B = 'crates/b/src/lib.rs';
const WARNED_B = `warning: unused variable: \`y\`\n --> ${REL_B}:1:5\n  |\nerror[E0425]: cannot find value \`x\`\n --> ${REL}:1:15\n  |\nerror: could not compile \`a\` (lib) due to 1 previous error`;
expect('KIT-T1672: errorFiles names an error site, never a warning\'s', errorFiles(WARNED_B, tree).map((f) => f.replace(/\\/g, '/')).join() === `${tree.replace(/\\/g, '/')}/${REL}` ? 1 : 0, 1);
const PRIVATE = `error[E0603]: function \`f\` is private\n --> ${REL}:1:15\n  |\n`;
const NOTE = `note: the function \`f\` is defined here\n --> ${REL_B}:1:5\n`;
expect('KIT-T2445: errorFiles names the first site of an error, never its note\'s, with the note\'s own line filtered out or not',
  [PRIVATE + NOTE, `${PRIVATE} --> ${REL_B}:1:5\n`].every((text) => errorFiles(text, tree).map((f) => f.replace(/\\/g, '/')).join() === `${tree.replace(/\\/g, '/')}/${REL}`) ? 1 : 0, 1);
const DIED = 'error: could not compile `vello_cpu` (lib)\n\nCaused by:\n  process didn\'t exit successfully: `rustc --crate-name vello_cpu` (exit code: 0xc0000409)';
expect('KIT-T1672: a bare could-not-compile (a compiler that died) names no package; one due to its errors does',
  packageCrates(DIED.replace('vello_cpu', 'a'), [crate]).length === 0 && packageCrates('error: could not compile `a` (lib test) due to 2 previous errors', [crate]).length === 1 ? 1 : 0, 1);
const markerOf = (dir) => readBroken().find((m) => m.crate.replace(/\\/g, '/').toLowerCase() === dir.replace(/\\/g, '/').toLowerCase());
recordToolWrite(tree, REL, 'hash-12', at(-3000), 'S1|agentRoadworks');
check('agentRoadworks', `${DIED}\nerror: could not compile \`image\` (lib)`, 'cargo test -p a');
const died = stop('agentRoadworks');
expect('KIT-T1672: a run whose compiler died is not "your last cargo check FAILED"; the edit is unverified, the check did not finish', died.status === 2 && !/FAILED/.test(died.stderr) && /did not finish/.test(died.stderr) ? 1 : 0, 1, died.stderr);
expect('KIT-T1672: and it marks no crate broken', !markerOf(crate) ? 1 : 0, 1);
recordToolWrite(tree, REL, 'hash-14', at(-3000), 'S1|agentKilled');
check('agentKilled', 'error: could not compile `rg-roadside-mesh` (lib)\n\nCaused by:\n  process didn\'t exit successfully: `rustc --crate-name rg_roadside_mesh` (exit code: 143)', 'cargo check -p a');
const killedStop = stop('agentKilled');
expect('KIT-T1672: a check whose compiler was killed (exit 143) neither credits nor condemns: unverified, did not finish', killedStop.status === 2 && /did not finish/.test(killedStop.stderr) && !/FAILED/.test(killedStop.stderr) ? 1 : 0, 1, killedStop.stderr);
recordToolWrite(tree, REL, 'hash-15', at(-3000), 'S1|agentLocked');
const LOCKED = 'error: linking with `link.exe` failed: exit code: 1104\n  |\n  = note: LINK : fatal error LNK1104: cannot open file \'D:\\w\\target\\debug\\deps\\street_census-0f1e.exe\'\n\nerror: could not compile `a` (test "street_census") due to 1 previous error';
check('agentLocked', LOCKED, 'cargo test -p a --test street_census');
const lockedStop = stop('agentLocked');
expect('KIT-T1675: a link that found its exe locked (LNK1104) is unverified, did not finish, never FAILED', lockedStop.status === 2 && /did not finish/.test(lockedStop.stderr) && !/FAILED/.test(lockedStop.stderr) ? 1 : 0, 1, lockedStop.stderr);
expect('KIT-T1675: and it marks no crate broken', !markerOf(crate) ? 1 : 0, 1);
check('agentLocked', 'error: failed to remove file `D:\\w\\target\\debug\\deps\\x.exe`\n\nCaused by:\n  The process cannot access the file because it is being used by another process. (os error 32)', 'cargo test -p a');
expect('KIT-T1675: a file in use by another process (os error 32) is unverified too', /did not finish/.test(stop('agentLocked').stderr) ? 1 : 0, 1);
check('agentLocked', `${LOCKED.replace('could not compile `a` (test "street_census") due to 1 previous error', '')}error[E0425]: cannot find value \`x\`\n --> ${REL}:1:15\n  |\nerror: could not compile \`a\` (lib) due to 1 previous error`, 'cargo test -p a');
expect('KIT-T1675 control: a real error beside a link lock still says FAILED', /FAILED/.test(stop('agentLocked').stderr) ? 1 : 0, 1);
check('agentKilled', '   Compiling a v0.1.0\nexit=124', 'timeout 165 cargo check -p a 2>&1 | tail -3; echo exit=$?');
const timedOut = stop('agentKilled');
expect('KIT-T1672: a check timed out with no error line (exit=124) is not credited: did not finish', timedOut.status === 2 && /did not finish/.test(timedOut.stderr) ? 1 : 0, 1, timedOut.stderr);
check('agentRoadworks', `error[E0425]: cannot find value \`x\`\n --> ${REL_B}:1:15\n  |\nerror: could not compile \`b\` (lib) due to 1 previous error`, 'cargo test -p a');
const elsewhere = stop('agentRoadworks');
expect('KIT-T1672: errors only in another crate do not fail the edited crate; it stays unverified, not FAILED', elsewhere.status === 2 && !/crates\/a: your last cargo check of it FAILED/.test(elsewhere.stderr) ? 1 : 0, 1, elsewhere.stderr);
check('agentRoadworks', '    Finished `dev` profile in 0.97s', 'cargo check -p a');
expect('KIT-T1672: the crate\'s own clean check then lets the writer finish', stop('agentRoadworks').status, 0);
check('agentWarned', '    Finished `dev` profile in 1s', 'cd ../b && cargo check -p b');
expect('KIT-T1672 setup: a clean check of crate b clears its marker', !markerOf(crateB) ? 1 : 0, 1);
check('agentWarned', WARNED_B, 'cargo check -p a');
expect('KIT-T1672: a warning in crate b next to an error in crate a marks only crate a broken', markerOf(crate) && !markerOf(crateB) ? 1 : 0, 1);
recordToolWrite(tree, REL, 'hash-13', at(-3000), 'S1|agentReal');
check('agentReal', FAILED_OUTPUT, 'cargo check -p a');
const real = stop('agentReal');
expect('KIT-T1672 control: a real error in the edited crate still says its last check FAILED', real.status === 2 && /FAILED/.test(real.stderr) ? 1 : 0, 1, real.stderr);

// KIT-T1924: a run the writer started (its record names the writer) that ended green counts at the writer's stop, read or not.
const queued = (id, writer, fields = {}) => run_(id, { writer, ...fields });
recordToolWrite(tree, REL, 'hash-16', at(-3000), 'S1|agentQueued');
expect('KIT-T1924 control: an edited crate and no check at all stays blocked', stop('agentQueued').status, 2);
queued('run-20261130000001-q0', 'S1|agentOther');
expect('KIT-T1924 control: another writer\'s green run credits nothing', stop('agentQueued').status, 2);
queued('run-20261130000001-q1', 'S1|agentQueued', { exit: 101 });
queued('run-20261130000001-q2', '', { status: 'running', exit: undefined });
queued('run-20261130000001-q3', 'S1|agentQueued', { startedAt: new Date(Date.now() - 60000).toISOString() });
queued('run-20261130000001-q4', 'S1|agentQueued', { command: 'cargo check -p a --tests; tail -5 x.txt' });
queued('run-20261130000001-q6', '', {});
expect('KIT-T1924 control: a red run, an unattributed running one, one started before the edit, a ;-joined one and an unattributed one credit nothing', stop('agentQueued').status, 2);
queued('run-20261130000001-q7', 'S1|agentQueued', { command: 'cargo check -p a --tests 2>&1 | tail -5' });
expect('KIT-T1924 control: a run of cargo check piped into tail whose record does not say pipefail applied credits nothing (the exit is tail\'s)', stop('agentQueued').status, 2);
queued('run-20261130000001-q8', 'S1|agentQueued', { command: 'cargo check -p a --tests 2>&1 | tail -5', pipefail: true });
expect('KIT-T1924: a run piped into tail whose record says pipefail applied and that ended exit 0 credits the crate, though never read', stop('agentQueued').status, 0);
recordToolWrite(tree, REL, 'hash-17', at(2000), 'S1|agentQueued');
expect('KIT-T1924 control: an edit after the run began is unverified again', stop('agentQueued').status, 2);

recordToolWrite(tree, REL, 'hash-18', at(-3000), 'S1|agentFixer');
check('agentFixer', FAILED_OUTPUT);
expect('KIT-T1924 control: the failed direct check marks the crate broken against the fixer', markerOf(crate) ? 1 : 0, 1);
queued('run-20261130000001-r1', 'S1|agentFixer', { startedAt: iso(-60000) });
expect('KIT-T1924 control: a green run that began before the break neither credits the later failure nor clears its marker', stop('agentFixer').status === 2 && markerOf(crate) ? 1 : 0, 1);
queued('run-20261130000001-r2', 'S1|agentFixer', { startedAt: iso(1000) });
expect('KIT-T1924: a green run begun after the break credits the crate and clears its broken marker', stop('agentFixer').status === 0 && !markerOf(crate) ? 1 : 0, 1);

const { EVERY_TOOL, wiredFor } = await import('../test-harness.mjs');
expect('crate-check is wired on PostToolUse for Bash and PowerShell and on SubagentStop', wiredFor('PostToolUse', 'crate-check.mjs', 'Bash', 'PowerShell') && wiredFor('SubagentStop', 'crate-check.mjs', EVERY_TOOL) ? 1 : 0, 1);

finish();

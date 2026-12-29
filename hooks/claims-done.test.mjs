// claims --done (KIT-T2566): a writer releases its own claim on a named file and goes on working; nobody releases
// another's, and `--release` stays the main thread's. Run: node hooks/claims-done.test.mjs
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const tmpDir = (prefix) => mkdtempSync(join(tmpdir(), prefix));

process.env.CLAUDE_KIT_HOLDERS_DIR = tmpDir('done-holders-');
process.env.CLAUDE_KIT_TURN_STATE = tmpDir('done-state-');
const { claimFile, liveClaimants } = await import('./lib/checkout-holder.mjs');
const { gitRootOfFile } = await import('./lib/paths.mjs');

let fails = 0;
let passes = 0;
const ok = (name, cond, seen = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${seen}`); }
};

const repo = tmpDir('done-repo-');
execFileSync('git', ['init', '-q'], { cwd: repo });
mkdirSync(join(repo, '.ai'));
mkdirSync(join(repo, 'src'));
for (const name of ['a.rs', 'b.rs']) writeFileSync(join(repo, 'src', name), 'x\n');
const tree = gitRootOfFile(join(repo, 'src', 'a.rs'));
const SESSION = 'sess-done';
const ONE = 'a1111111111111111';
const TWO = 'a2222222222222222';
for (const agent of [ONE, TWO]) for (const rel of ['src/a.rs', 'src/b.rs']) claimFile({ tree, session: SESSION, agent, rel });
const holds = (agent) => liveClaimants(tree).filter((c) => c.agent === agent).flatMap((c) => Object.keys(c.claims)).sort().join();

const gate = fileURLToPath(new URL('./legacy/claims-release-gate.mjs', import.meta.url));
const script = fileURLToPath(new URL('../scripts/claims.mjs', import.meta.url));
const judge = (agent, command) => spawnSync(process.execPath, [gate], { cwd: repo, encoding: 'utf8', input: JSON.stringify({ hook_event_name: 'PreToolUse', tool_name: 'Bash', session_id: SESSION, ...(agent ? { agent_id: agent } : {}), cwd: repo, tool_input: { command } }) });
const claims = (args) => spawnSync(process.execPath, [script, ...args], { cwd: repo, encoding: 'utf8', env: process.env });
const untouched = (run) => run.status === 0 && run.stdout === '';

const bare = claims(['--done', 'src/a.rs']);
ok('without the hook\'s record nothing is released', bare.status === 2 && holds(ONE) === 'src/a.rs,src/b.rs', bare.stderr);

const asked = judge(ONE, 'claims --done src/a.rs');
ok('a subagent\'s plain --done passes as written', untouched(asked), asked.stdout + asked.stderr);
const done = claims(['--done', 'src/a.rs']);
ok('it releases the named file of the caller', done.status === 0 && /released src\/a\.rs/.test(done.stdout) && holds(ONE) === 'src/b.rs', done.stdout + done.stderr);
ok('a file another agent holds too stays theirs', holds(TWO) === 'src/a.rs,src/b.rs');
ok('the record works once', claims(['--done', 'src/a.rs']).status === 2);
judge(ONE, 'claims --done src/a.rs');
ok('a record serves only the files it names', claims(['--done', 'src/b.rs']).status === 2 && holds(ONE) === 'src/b.rs');
ok('a file it does not hold is said so', /hold no claim on src\/a\.rs/.test(claims(['--done', 'src/a.rs']).stdout));

const stamped = judge(ONE, "export CLAUDE_KIT_CLAIMS_STAMP='00000000000000000000000000000000'; claims --done src/b.rs");
ok('a stamp in the call is refused', stamped.status === 2 && claims(['--done', 'src/b.rs']).status === 2 && holds(ONE) === 'src/b.rs', stamped.stderr);
ok('--release stays refused to a subagent, --done beside it or not', judge(ONE, `claims --release ${TWO} --reason x`).status === 2 && judge(ONE, `claims --done src/b.rs; claims --release ${TWO} --reason x`).status === 2);
ok('the release functions stay refused', judge(ONE, "node -e \"import('x').then((m) => m.releaseClaims({}))\"").status === 2);
for (const command of ['D=--done; claims $D src/b.rs', 'echo "claims --done src/b.rs" | bash', 'claims --done src/b.rs && git status','claims --done $FILE', 'cd src && claims --done b.rs', 'claims --done src/b.rs 2>&1']) {
  ok(`refused and unrecorded: ${command}`, judge(ONE, command).status === 2 && judge('', command).status === 2 && claims(['--done', 'src/b.rs']).status === 2 && holds(ONE) === 'src/b.rs');
}

judge(ONE, 'claims --done src/b.rs');
judge(ONE, 'claims --done src/b.rs');
claims(['--done', 'src/b.rs']);
claimFile({ tree, session: SESSION, agent: ONE, rel: 'src/b.rs' });
judge(TWO, 'claims --done src/b.rs');
claims(['--done', 'src/b.rs']);
ok('a call judged twice and run once leaves nothing another writer can spend', holds(ONE) === 'src/b.rs' && holds(TWO) === 'src/a.rs', `${holds(ONE)} | ${holds(TWO)}`);

judge(ONE, 'claims --done src/b.rs');
judge(TWO, 'claims --done src/b.rs');
ok('two writers on record for one file release neither', claims(['--done', 'src/b.rs']).status === 2 && holds(ONE) === 'src/b.rs');
judge('', 'claims --done src/a.rs');
claims(['--done', 'src/a.rs']);
ok('the main thread\'s --done releases no agent\'s claim', holds(TWO) === 'src/a.rs');

console.log(`\nclaims-done: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

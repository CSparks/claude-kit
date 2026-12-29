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
const stampOf = (run) => /CLAUDE_KIT_CLAIMS_STAMP='([0-9a-f]+)'/.exec(run.stdout ? JSON.parse(run.stdout).hookSpecificOutput.updatedInput.command : '')?.[1] || '';
const claims = (args, stamp) => spawnSync(process.execPath, [script, ...args], { cwd: repo, encoding: 'utf8', env: { ...process.env, CLAUDE_KIT_CLAIMS_STAMP: stamp } });

const bare = claims(['--done', 'src/a.rs'], '');
ok('without the hook\'s stamp nothing is released', bare.status === 2 && holds(ONE) === 'src/a.rs,src/b.rs', bare.stderr);

const asked = judge(ONE, 'claims --done src/a.rs');
ok('a subagent\'s own --done passes and is stamped', asked.status === 0 && stampOf(asked) !== '', asked.stderr);
const stamp = stampOf(asked);
const done = claims(['--done', 'src/a.rs'], stamp);
ok('it releases the named file of the caller', done.status === 0 && /released src\/a\.rs/.test(done.stdout) && holds(ONE) === 'src/b.rs', done.stdout + done.stderr);
ok('the other writer\'s claims stand', holds(TWO) === 'src/a.rs,src/b.rs');
ok('the stamp works once', claims(['--done', 'src/b.rs'], stamp).status === 2 && holds(ONE) === 'src/b.rs');
ok('a file it does not hold is said so', /hold no claim on src\/a\.rs/.test(claims(['--done', 'src/a.rs'], stampOf(judge(ONE, 'claims --done src/a.rs'))).stdout));

ok('--release stays refused to a subagent, --done beside it or not', judge(ONE, `claims --release ${TWO} --reason x`).status === 2 && judge(ONE, `claims --done src/b.rs; claims --release ${TWO} --reason x`).status === 2);
ok('the release functions stay refused', judge(ONE, "node -e \"import('x').then((m) => m.releaseClaims({}))\"").status === 2);
ok('a done stamp is no release stamp', claims(['--release', TWO, '--reason', 'x'], stampOf(judge(ONE, 'claims --done src/b.rs'))).status === 2 && holds(TWO) === 'src/a.rs,src/b.rs');

const main = stampOf(judge('', 'claims --done src/a.rs'));
claims(['--done', 'src/a.rs'], main);
ok('the main thread\'s --done releases no agent\'s claim', holds(TWO) === 'src/a.rs,src/b.rs');

console.log(`\nclaims-done: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

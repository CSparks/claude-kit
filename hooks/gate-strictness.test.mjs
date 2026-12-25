// gate-strictness (KIT-D190): every hook block is recorded with its check id; a verdict says whether the block stopped
// reasonable work; checks that repeatedly stopped it are loosen candidates, with the count and examples.
// Run: node hooks/gate-strictness.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { reporter } from './test-harness.mjs';
import { checkIdOf, strictChecks } from './legacy/lib/blocks-hit.mjs';

const { ok, done } = reporter('gate-strictness');
const home = mkdtempSync(join(tmpdir(), 'gate-strictness-home-'));
process.env.CLAUDE_HOME = home;
const { LOOSEN_MIN_STOPS, readEvents, recordBlock, recordVerdict, reportLines, strictnessReport } = await import('./lib/gate-strictness.mjs');
const { run } = await import('../scripts/gate-strictness.mjs');

const BLOCK_TEXT = 'BLOCKED: x\nTo exclude from this check (id: store-grep) — add ONE:';
ok('checkIdOf reads the id from a refusal footer', checkIdOf(BLOCK_TEXT) === 'store-grep');
ok('checkIdOf falls back when the text names none', checkIdOf('BLOCKED: nothing', 'pre-write') === 'pre-write');

ok('nothing recorded yet reads as an empty report', reportLines(strictnessReport({ events: [], filings: [] }))[0] === 'No gate blocks recorded yet.');

for (let i = 0; i < LOOSEN_MIN_STOPS + 1; i += 1) recordBlock({ session: 's1', check: 'closing-reply', project: 'p', line: `BLOCKED: reply ${i}` });
recordBlock({ session: 's1', check: 'store-grep', project: 'p', line: 'BLOCKED: read' });
for (let i = 0; i < LOOSEN_MIN_STOPS; i += 1) recordVerdict({ check: 'closing-reply', stopped: true, note: `reply ${i} had more to say` });
recordVerdict({ check: 'store-grep', stopped: true, note: 'one stop only' });
recordVerdict({ check: 'store-grep', stopped: false, note: 'fair' });

ok('blocks and verdicts reach the file', readEvents().length === LOOSEN_MIN_STOPS + 1 + 1 + LOOSEN_MIN_STOPS + 2);
const report = strictnessReport({ filings: [{ gate: 'closing-reply', id: 'KIT-T1' }, { gate: 'prose-ask', id: 'KIT-T2' }] });
const row = (check) => report.checks.find((c) => c.check === check);
ok('a check with enough stopped-reasonable-work verdicts is a loosen candidate', report.candidates.map((c) => c.check).join() === 'closing-reply');
ok('the row carries blocks, stopped count, captures and examples', row('closing-reply').blocks === LOOSEN_MIN_STOPS + 1 && row('closing-reply').stopped === LOOSEN_MIN_STOPS && row('closing-reply').captures === 1 && row('closing-reply').examples.length > 0);
ok('a check below the threshold is listed but not a candidate', row('store-grep').stopped === 1 && row('store-grep').fair === 1 && !report.candidates.some((c) => c.check === 'store-grep'));
ok('a process-failure capture of a check that never blocked still has a row', row('prose-ask').captures === 1 && row('prose-ask').blocks === 0);
const text = reportLines(report).join('\n');
ok('the report names the candidate with its count and an example, and says loosening goes to the maintainer', /closing-reply: 3 stopped reasonable work/.test(text) && /e\.g\. reply 0 had more to say/.test(text) && /maintainer first/.test(text));

const lines = [];
ok('the CLI marks a verdict', run(['mark', 'prose-ask', 'stopped', 'a', 'long', 'answer'], (l) => lines.push(l)) === 0 && readEvents().some((e) => e.check === 'prose-ask' && e.stopped && e.note === 'a long answer'));
ok('the CLI reports', run(['report'], (l) => lines.push(l)) === 0 && lines.some((l) => l.startsWith('Loosen candidates')));
ok('the CLI refuses a bad verdict word', run(['mark', 'x', 'maybe'], () => {}) === 1);

const cli = spawnSync(process.execPath, [fileURLToPath(new URL('../scripts/gate-strictness.mjs', import.meta.url)), 'report'], { env: { ...process.env, CLAUDE_HOME: home }, encoding: 'utf8' });
ok('the script run as a program prints the report', cli.status === 0 && /Loosen candidates/.test(cli.stdout));
const agentReport ='Done.\nBlocks hit: one-file-search (process failure, counted); closing-reply (gate too strict: it held a reply with more to say)';
ok('an agent report calls the too-strict checks', strictChecks(agentReport, ['one-file-search', 'closing-reply']).join() === 'closing-reply');
ok('a report with no Blocks hit line calls none', strictChecks('too strict closing-reply', ['closing-reply']).length === 0);

const repo = mkdtempSync(join(tmpdir(), 'gate-strictness-repo-'));
mkdirSync(join(repo, '.ai'), { recursive: true });
mkdirSync(join(repo, 'src'), { recursive: true });
execFileSync('git', ['init', '-q'], { cwd: repo });
writeFileSync(join(repo, '.ai', 'config.yml'), 'key: GS\n');
const runner = fileURLToPath(new URL('./legacy/compat-run.mjs', import.meta.url));
const before = readEvents().length;
const blocked = spawnSync(process.execPath, [runner, 'pre-write.mjs'], {
  cwd: repo,
  env: { ...process.env, CLAUDE_HOME: home, CLAUDE_KIT_LIVE: '1', CLAUDE_PLUGIN_ROOT: fileURLToPath(new URL('..', import.meta.url)) },
  input: JSON.stringify({ cwd: repo, session_id: 'e2e', hook_event_name: 'PreToolUse', tool_name: 'Write', tool_input: { file_path: join(repo, 'src', 'example.mjs'), content: 'doThing(12345);\n' } }),
  encoding: 'utf8',
});
const added = readEvents().slice(before).filter((e) => e.kind === 'block');
recordBlock({ check: 'no-session', project: 'p', line: 'BLOCKED' });
ok('a block with no session (a test run) is not recorded', !readEvents().some((e) => e.check === 'no-session'));
ok('a real hook block through the launcher is recorded with its check id', blocked.status === 2 && added.length === 1 && added[0].check === 'magic-numbers' && added[0].session === 'e2e');

done();

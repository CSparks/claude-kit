#!/usr/bin/env node
// cap-file.test.mjs — `cap --file <path>` captures the file's text, as `t notes --file` does (KIT-T2183). Drives the real
// CLI in a throwaway repo.
// Run: node scripts/cap-file.test.mjs

import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { cleanup, reporter } from '../hooks/test-harness.mjs';

const { ok, done } = reporter('cap-file');
const CAP = fileURLToPath(new URL('./cap.mjs', import.meta.url));
const CONFIG = 'classifications:\n  bug:     { routes_to: tickets, priority: high, blocking: never }\nids:\n  key: "RCP"\n  prefix: "RCP-T"\n  pad: 3\n';
const PROSE = 'the line has no "heredoc"; copy `a` | tee $b > c';

const repo = mkdtempSync(join(tmpdir(), 'kit-cap-file-'));
const inbox = join(repo, '.ai', 'inbox');
mkdirSync(inbox, { recursive: true });
writeFileSync(join(repo, '.ai', 'config.yml'), CONFIG);
const textFile = join(repo, 'text.md');
writeFileSync(textFile, `${PROSE}\nsecond line\n`);
const run = (...args) => spawnSync(process.execPath, [CAP, ...args], {
  cwd: repo, encoding: 'utf8', env: { ...process.env, CLAUDE_KIT_REGISTRY: join(repo, 'none.json'), CLAUDE_KIT_BUG_STORE: 'off' },
});
const captured = () => readdirSync(inbox).map((name) => readFileSync(join(inbox, name), 'utf8')).join('\n');

try {
  const typed = run('bug', '--file', textFile);
  ok('a typed capture from a file is written whole', typed.status === 0 && captured().includes(PROSE) && captured().includes('second line') && captured().includes('(bug)'));
  ok('the flag and the path are not captured as words', !captured().includes('--file') && !captured().includes('text.md'));
  const both = run('bug', 'some words', '--file', textFile);
  ok('words beside --file are refused', both.status === 1 && /not both/.test(both.stderr));
  const missing = run('bug', '--file', join(repo, 'absent.md'));
  ok('an unreadable file writes nothing', missing.status === 1 && /nothing was written/.test(missing.stderr));
  const bare = run('bug', '--file');
  ok('--file with no path writes nothing', bare.status === 1);
  ok('the refusals added no capture', readdirSync(inbox).length === 1);
  mkdirSync(join(repo, '.ai', 'tickets'), { recursive: true });
  const filed = spawnSync(process.execPath, [CAP, 'bug', '--file', textFile], {
    cwd: repo, encoding: 'utf8', env: { ...process.env, CLAUDE_KIT_REGISTRY: join(repo, 'none.json'), CLAUDE_KIT_BUG_STORE: repo },
  });
  const names = readdirSync(join(repo, '.ai', 'tickets'));
  const ticket = names.length ? readFileSync(join(repo, '.ai', 'tickets', names[0]), 'utf8') : '';
  const title = /^title: (.*)$/m.exec(ticket)?.[1] ?? '';
  ok('a kit ticket from a file has a one-line title and both lines in its body',
    filed.status === 0 && title.includes('heredoc') && !title.includes('second line') && ticket.includes(PROSE) && ticket.includes('second line'));
} finally {
  cleanup(repo);
}
done();

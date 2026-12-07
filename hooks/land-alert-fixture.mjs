// land-alert-fixture.mjs — a scratch git repo with bug tickets, and a Stop-hook run of land-alert.mjs against a closing reply
// (shared by the land-alert open-bug tests).
//
//   ticket({ id, title, priority, status, files, body }) -> ticket file text
//   repo(tickets) -> { dir, commit(paths, message) -> sha, commitText({ path: text }, message) -> sha }
//   stop(dir, reply) -> { code, err }

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const HOOK = fileURLToPath(new URL('./land-alert.mjs', import.meta.url));
const TURN_AGE_MS = 20000;

export const ticket = ({ id, title, priority = 'high', status = 'todo', files = '[]', body = '' }) => `---\nid: ${id}\ntitle: ${title}\ntype: bug\nstatus: ${status}\npriority: ${priority}\nlabels: []\nfiles: ${files}\n---\n\n## Description\n${body}\n`;

export function repo(tickets) {
  const dir = mkdtempSync(join(tmpdir(), 'oba-'));
  const git = (...args) => execFileSync('git', args, { cwd: dir, encoding: 'utf8' });
  git('init', '-q');
  git('config', 'user.email', 'test@example.com');
  git('config', 'user.name', 'Test');
  git('config', 'core.autocrlf', 'false');
  mkdirSync(join(dir, '.ai', 'tickets'), { recursive: true });
  for (const [name, text] of Object.entries(tickets)) writeFileSync(join(dir, '.ai', 'tickets', name), text);
  return { dir, commit(paths, message) {
    for (const p of paths) { mkdirSync(dirname(join(dir, p)), { recursive: true }); writeFileSync(join(dir, p), `${p} ${Math.random()}\n`); }
    git('add', '-A');
    git('commit', '-q', '-m', message);
    return git('rev-parse', 'HEAD').trim();
  }, commitText(files, message) {
    for (const [p, text] of Object.entries(files)) { mkdirSync(dirname(join(dir, p)), { recursive: true }); writeFileSync(join(dir, p), text); }
    git('add', '-A');
    git('commit', '-q', '-m', message);
    return git('rev-parse', 'HEAD').trim();
  } };
}

export function stop(dir, reply) {
  const transcript = join(dir, 'transcript.jsonl');
  const ts = new Date(Date.now() - TURN_AGE_MS).toISOString();
  writeFileSync(transcript, [
    JSON.stringify({ type: 'user', message: { role: 'user', content: 'go' }, timestamp: ts }),
    JSON.stringify({ type: 'assistant', message: { role: 'assistant', content: [{ type: 'text', text: 'working' }] } }),
  ].join('\n'));
  const r = spawnSync(process.execPath, [HOOK], { cwd: dir, encoding: 'utf8', input: JSON.stringify({ transcript_path: transcript, last_assistant_message: reply }), env: { ...process.env, CLAUDE_KIT_TURN_STATE: mkdtempSync(join(tmpdir(), 'oba-ts-')) } });
  return { code: r.status, err: r.stderr || '' };
}

// sync-data-fixture.mjs — shared world builder for the sync-data tests: a bare remote, clone A (this machine's data
// repo) and a project repo whose .ai is a junction into A's projects/projX store. Machine B is another clone.
//   newBase()            a temp folder removed by cleanup()
//   world(base)          -> { bare, a, proj };  clone(bare, name, base) -> another machine
//   runHook(proj)        runs hooks/sync-data.mjs there with the alert file in a temp home -> { code, out }
//   alertText()          the pending data-sync alert text, '' when none
//   sh, commitAll, appendLines, remoteHead, cleanup

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync, rmSync, symlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const HOOK = join(dirname(fileURLToPath(import.meta.url)), '..', 'sync-data.mjs');
const fixtures = [];
const ALERT_HOME = newBase('kit-sync-alert-');
process.env.CLAUDE_KIT_DATA_SYNC_HOME = ALERT_HOME;

export function newBase(prefix = 'kit-sync-') {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  fixtures.push(dir);
  return dir;
}
export function cleanup() {
  for (const f of fixtures) { try { rmSync(f, { recursive: true, force: true }); } catch { /* best-effort */ } }
}
export function sh(args, cwd) {
  return execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
}
export function clone(bare, name, base) {
  const d = join(base, name);
  sh(['clone', '-q', bare, d], base);
  sh(['config', 'user.email', 'test@test'], d);
  sh(['config', 'user.name', 'test'], d);
  return d;
}
export const alertText = () => { try { return readFileSync(join(ALERT_HOME, 'alert.txt'), 'utf8'); } catch { return ''; } };
export function runHook(projDir) {
  const r = spawnSync(process.execPath, [HOOK], { input: '{}', cwd: projDir, encoding: 'utf8', env: process.env });
  return { code: r.status, out: `${r.stdout || ''}${r.stderr || ''}` };
}
export function commitAll(repo, msg) {
  sh(['add', '-A'], repo);
  sh(['commit', '-q', '-m', msg], repo);
}
export function appendLines(file, text) {
  writeFileSync(file, `${existsSync(file) ? readFileSync(file, 'utf8') : ''}${text}`);
}
export function world(base) {
  const bare = join(base, 'remote.git');
  mkdirSync(bare);
  sh(['init', '-q', '--bare', bare], base);
  const a = clone(bare, 'dataA', base);
  mkdirSync(join(a, 'projects', 'projX', 'tickets'), { recursive: true });
  writeFileSync(join(a, 'projects', 'projX', 'tickets', 'X-T001-seed.md'), '---\nid: X-T001\ntitle: seed\nstatus: todo\n---\n');
  commitAll(a, 'seed');
  sh(['push', '-q', '-u', 'origin', 'HEAD'], a);
  const proj = join(base, 'proj');
  mkdirSync(proj);
  sh(['init', '-q', proj], base);
  symlinkSync(join(a, 'projects', 'projX'), join(proj, '.ai'), 'junction');
  return { bare, a, proj };
}
export const remoteHead = (bare) => sh(['rev-parse', 'HEAD'], bare).trim();

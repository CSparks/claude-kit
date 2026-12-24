// framework-pin-hooks.test.mjs — the session-start pin step wires the framework submodule's pre-push gate (KIT-T1300,
// KIT-T2230): a submodule tracking .githooks/pre-push with no core.hooksPath gets it set in its own config and says so; a
// configured path, a hook in its git dir or a folder that is no submodule of the project is left as it is and flagged with
// the command; a framework with no tracked hook says so.
// Run: node hooks/framework-pin-hooks.test.mjs

import { readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { frameworkPinReport } from './lib/framework-pin.mjs';
import { pushHookStatus } from './lib/push-hooks.mjs';
import { SUB, cleanup, commit, consumer, git, identify, tmp, upstream, write } from './framework-pin-fixture.mjs';
import { reporter } from './test-harness.mjs';

const { ok, done } = reporter('framework-pin-hooks');
const cache = tmp('kit-pin-hooks-cache-');
process.env.CLAUDE_KIT_CACHE_DIR = cache;
process.env.CLAUDE_KIT_REGISTRY = join(cache, 'projects.json');
write(cache, 'projects.json', JSON.stringify({ projects: {} }));

const report = (c) => {
  readdirSync(cache).filter((f) => f.startsWith('fetched-')).forEach((f) => rmSync(join(cache, f)));
  return frameworkPinReport(c.root, { fetch: false });
};
const hookLine = (text) => text.split('\n').find((l) => /pre-push gate/.test(l)) || '';
const hooksPath = (dir) => {
  try { return git(dir, 'config', '--local', '--get', 'core.hooksPath').trim(); } catch { return ''; }
};
const NOT_WIRED = /^!! pre-push gate NOT wired: \.githooks\/pre-push is tracked.*git -C '[^'\n]+' config core\.hooksPath '\.githooks'/;

try {
  const plain = consumer(upstream());
  ok('a framework with no tracked pre-push says so on one line, no !!', hookLine(await report(plain)) === 'pre-push gate: none tracked');
  ok('and nothing is set', hooksPath(plain.sub) === '');

  const up = upstream();
  commit(up, 'gate', { '.githooks/pre-push': '#!/bin/sh\nexit 0\n' });

  const fresh = consumer(up);
  const text = await report(fresh);
  ok('a new unwired submodule is wired at session start', hooksPath(fresh.sub) === '.githooks' && pushHookStatus(fresh.sub).status === 'wired', hookLine(text));
  ok('the report says it was wired now, on one line, no !!', /^pre-push gate: wired \(core\.hooksPath set/.test(hookLine(text)) && text.split('\n').filter((l) => /pre-push gate/.test(l)).length === 1, hookLine(text));
  ok('the next start reports it wired', hookLine(await report(fresh)) === 'pre-push gate: wired');

  const configured = consumer(up);
  git(configured.sub, 'config', 'core.hooksPath', 'mine');
  ok('a hooks path someone set is never overwritten, and is flagged', NOT_WIRED.test(hookLine(await report(configured))) && hooksPath(configured.sub) === 'mine');

  const owned = consumer(up);
  writeFileSync(resolve(owned.sub, git(owned.sub, 'rev-parse', '--git-path', 'hooks').trim(), 'post-checkout'), '#!/bin/sh\nexit 0\n');
  ok('a submodule with its own hook in the git dir is left alone and flagged', NOT_WIRED.test(hookLine(await report(owned))) && hooksPath(owned.sub) === '');

  const nested = { root: tmp('kit-pin-nested-') };
  git(nested.root, 'init', '-q', '-b', 'main');
  identify(nested.root);
  write(nested.root, '.gitmodules', `[submodule "${SUB}"]\n\tpath = ${SUB}\n\turl = ${up.replace(/\\/g, '/')}\n`);
  git(nested.root, 'clone', '-q', up, SUB);
  const cloned = await report(nested);
  ok('a plain clone listed as a submodule is flagged, never wired', NOT_WIRED.test(hookLine(cloned)) && hooksPath(join(nested.root, SUB)) === '', hookLine(cloned));
} finally {
  cleanup();
}
done();

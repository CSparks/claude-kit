// framework-pin-hooks.test.mjs — the session-start pin step wires the framework submodule's pre-push gate (KIT-T1300,
// KIT-T2230) only when the submodule's own origin is that of the framework the machine registry names (KIT-T2246): a
// configured path, a hook in its git dir, a folder that is no submodule of the project or any other origin is left as it is
// and flagged with the command; a framework with no tracked hook says so.
// Run: node hooks/framework-pin-hooks.test.mjs

import { readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { frameworkPinReport } from './lib/framework-pin.mjs';
import { hookWiringLine } from './lib/framework-pin/hook-wiring.mjs';
import { normalOrigin } from './lib/framework-pin/trusted-origin.mjs';
import { pushHookStatus } from './lib/push-hooks.mjs';
import { SUB, cleanup, commit, consumer, git, identify, tmp, upstream, write } from './framework-pin-fixture.mjs';
import { reporter } from './test-harness.mjs';

const { ok, done } = reporter('framework-pin-hooks');
const cache = tmp('kit-pin-hooks-cache-');
process.env.CLAUDE_KIT_CACHE_DIR = cache;
process.env.CLAUDE_KIT_REGISTRY = join(cache, 'projects.json');

const TRUSTED = 'https://example.test/owner/framework.git';
const register = (dir) => write(cache, 'projects.json', JSON.stringify({ projects: dir ? { [SUB]: dir } : {} }));
const setOrigin = (dir, url) => git(dir, 'config', 'remote.origin.url', url);

/** A checkout standing for the framework the machine registry names, with `url` as its origin. */
const registeredFramework = (up, url = TRUSTED) => {
  const dir = tmp('kit-pin-framework-');
  git(dir, 'clone', '-q', up, '.');
  setOrigin(dir, url);
  return dir;
};

/** A consumer whose submodule has `url` as its origin. */
const project = (up, url = TRUSTED) => {
  const c = consumer(up);
  setOrigin(c.sub, url);
  return c;
};

const report = (c) => {
  readdirSync(cache).filter((f) => f.startsWith('fetched-')).forEach((f) => rmSync(join(cache, f)));
  return frameworkPinReport(c.root, { fetch: false });
};
const hookLine = (text) => text.split('\n').find((l) => /pre-push gate/.test(l)) || '';
const hooksPath = (dir) => {
  try { return git(dir, 'config', '--local', '--get', 'core.hooksPath').trim(); } catch { return ''; }
};
const NOT_WIRED = /^!! pre-push gate NOT wired: \.githooks\/pre-push is tracked.*git -C '[^'\n]+' config core\.hooksPath '\.githooks'/;

/** Runs the wiring step alone: refused means flagged with the command and nothing set; a wrong wiring is undone for the next case. */
function refused(name, c) {
  const line = hookWiringLine(c.root, SUB);
  const set = hooksPath(c.sub);
  ok(name, NOT_WIRED.test(line) && set === '', line);
  if (set) git(c.sub, 'config', '--unset', 'core.hooksPath');
}

try {
  const bare = upstream();
  register(registeredFramework(bare));
  const plain = project(bare);
  ok('a framework with no tracked pre-push says so on one line, no !!', hookLine(await report(plain)) === 'pre-push gate: none tracked');
  ok('and nothing is set', hooksPath(plain.sub) === '');

  const up = upstream();
  commit(up, 'gate', { '.githooks/pre-push': '#!/bin/sh\nexit 0\n' });
  const framework = registeredFramework(up);
  register(framework);

  const fresh = project(up);
  const text = await report(fresh);
  ok('a new unwired submodule of the trusted origin is wired at session start', hooksPath(fresh.sub) === '.githooks' && pushHookStatus(fresh.sub).status === 'wired', hookLine(text));
  ok('the report says it was wired now, on one line, no !!', /^pre-push gate: wired \(core\.hooksPath set/.test(hookLine(text)) && text.split('\n').filter((l) => /pre-push gate/.test(l)).length === 1, hookLine(text));
  ok('the next start reports it wired', hookLine(await report(fresh)) === 'pre-push gate: wired');

  const spelled = project(up, 'https://EXAMPLE.test/owner/framework/');
  await report(spelled);
  ok('host case, a trailing slash and a missing .git are the same origin', hooksPath(spelled.sub) === '.githooks');

  const configured = project(up);
  git(configured.sub, 'config', 'core.hooksPath', 'mine');
  ok('a hooks path someone set is never overwritten, and is flagged', NOT_WIRED.test(hookLine(await report(configured))) && hooksPath(configured.sub) === 'mine');

  const owned = project(up);
  writeFileSync(resolve(owned.sub, git(owned.sub, 'rev-parse', '--git-path', 'hooks').trim(), 'post-checkout'), '#!/bin/sh\nexit 0\n');
  refused('a submodule with its own hook in the git dir is left alone and flagged', owned);

  const nested = { root: tmp('kit-pin-nested-') };
  nested.sub = join(nested.root, SUB);
  git(nested.root, 'init', '-q', '-b', 'main');
  identify(nested.root);
  write(nested.root, '.gitmodules', `[submodule "${SUB}"]\n\tpath = ${SUB}\n\turl = ${up.replace(/\\/g, '/')}\n`);
  git(nested.root, 'clone', '-q', up, SUB);
  setOrigin(nested.sub, TRUSTED);
  refused('a plain clone listed as a submodule is flagged, never wired', nested);

  const probe = project(up, 'https://example.test/other/framework.git');
  const asOrigin = (url) => {
    setOrigin(probe.sub, url);
    return probe;
  };
  refused('a submodule with another origin is not wired and is reported', probe);

  const lookAlikes = {
    'an extra path segment': 'https://example.test/owner/framework/extra',
    'a longer host': 'https://example.test.evil.test/owner/framework.git',
    'the trusted host as user info': 'https://example.test@evil.test/owner/framework.git',
    'added user info': 'https://someone@example.test/owner/framework.git',
    'a dot-dot path': 'https://example.test/owner/other/../framework.git',
    'another path letter case': 'https://example.test/Owner/framework.git',
    'another port': 'https://example.test:8443/owner/framework.git',
    'the ssh form': 'git@example.test:owner/framework.git',
  };
  for (const [what, url] of Object.entries(lookAlikes)) refused(`a look-alike origin is not wired: ${what}`, asOrigin(url));

  asOrigin('alias:framework');
  git(probe.sub, 'config', `url.${TRUSTED}.insteadOf`, 'alias:framework');
  refused('an insteadOf rewrite in the project cannot fake the origin', probe);
  git(probe.sub, 'config', '--unset', `url.${TRUSTED}.insteadOf`);

  git(probe.sub, 'config', '--unset', 'remote.origin.url');
  write(probe.root, 'fake.gitconfig', `[remote "origin"]\n\turl = ${TRUSTED}\n`);
  git(probe.sub, 'config', 'include.path', join(probe.root, 'fake.gitconfig').replace(/\\/g, '/'));
  refused('an origin that only an included file supplies is not wired', probe);
  git(probe.sub, 'config', '--unset', 'include.path');

  asOrigin(TRUSTED);
  git(probe.sub, 'config', '--add', 'remote.origin.url', 'https://example.test/other/framework.git');
  refused('a submodule with two origin URLs is not wired', probe);
  git(probe.sub, 'config', '--unset-all', 'remote.origin.url');
  asOrigin(TRUSTED);

  register(null);
  refused('no registered framework means not wired', probe);

  register(tmp('kit-pin-no-repo-'));
  refused('a registered framework folder that is no repository means not wired', probe);

  const originless = registeredFramework(up);
  git(originless, 'config', '--unset', 'remote.origin.url');
  register(originless);
  refused('a registered framework with no origin means not wired', probe);

  register(probe.sub);
  refused('a framework registered inside the opened project is never read as the trusted value', probe);

  ok('the host of an scp form is compared without letter case', normalOrigin('git@Example.TEST:owner/framework') === normalOrigin('git@example.test:owner/framework.git'));
  ok('a drive path is compared as written', normalOrigin('D:/Repos/framework') === 'D:/Repos/framework');
} finally {
  cleanup();
}
done();

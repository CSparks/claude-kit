// framework-pin-hooks.test.mjs — the session-start pin step wires the framework submodule's pre-push gate (KIT-T1300,
// KIT-T2230) only when the framework checkout the machine registry names is listed by the maintainer, the submodule's origin
// is that checkout's, and its HEAD and hook files are the framework's (KIT-T2246). Anything else is reported without a wiring
// command; the command is printed only for a verified submodule whose own hooks setup is left as it is.
// Run: node hooks/framework-pin-hooks.test.mjs

import { readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';
import { frameworkPinReport } from './lib/framework-pin.mjs';
import { hookWiringLine } from './lib/framework-pin/hook-wiring.mjs';
import { normalOrigin } from './lib/framework-pin/trusted-origin.mjs';
import { pushHookStatus } from './lib/push-hooks.mjs';
import { SUB, cleanup, commit, consumer, git, identify, tmp, upstream, write } from '../framework-pin-fixture.mjs';
import { reporter } from '../test-harness.mjs';

const { ok, done } = reporter('framework-pin-hooks');
const cache = tmp('kit-pin-hooks-cache-');
process.env.CLAUDE_KIT_CACHE_DIR = cache;
process.env.CLAUDE_KIT_REGISTRY = join(cache, 'projects.json');

const TRUSTED = 'https://example.test/owner/framework.git';
const HOOK_FILE = '.githooks/pre-push';
const HOOK_TEXT = '#!/bin/sh\nexit 0\n';
// The session-start hook's own time limit.
const STEP_BUDGET_MS = 15000;
const register = (dir, { listed = true } = {}) => write(cache, 'projects.json', JSON.stringify({ projects: dir ? { [SUB]: dir } : {}, trustedScripts: dir && listed ? [dir] : [] }));
const setOrigin = (dir, url) => git(dir, 'config', 'remote.origin.url', url);

/** A checkout standing for the framework the machine registry names, with `url` as its origin. */
const registeredFramework = (up, url = TRUSTED) => {
  const dir = tmp('kit-pin-framework-');
  git(dir, 'clone', '-q', up, '.');
  setOrigin(dir, url);
  return identify(dir);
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
const WITH_COMMAND = /^!! pre-push gate NOT wired: \.githooks\/pre-push is tracked.*git -C '[^'\n]+' config core\.hooksPath '\.githooks'/;
const UNVERIFIED = /^!! pre-push gate NOT wired: .*not verified as the framework's.*review/;
const UNLISTED = /^!! pre-push gate NOT wired: .*not listed.*registry-set\.mjs trust-scripts/;

/** Runs the wiring step alone: refused means the expected line, no wiring command and nothing set; a wrong wiring is undone for the next case. */
function refused(name, c, expected = UNVERIFIED) {
  const line = hookWiringLine(c.root, SUB);
  const set = hooksPath(c.sub);
  ok(name, expected.test(line) && !line.includes('core.hooksPath') && set === '', line);
  if (set) git(c.sub, 'config', '--unset', 'core.hooksPath');
}

try {
  const bare = upstream();
  register(registeredFramework(bare));
  const plain = project(bare);
  ok('a framework with no tracked pre-push says so on one line, no !!', hookLine(await report(plain)) === 'pre-push gate: none tracked');
  ok('and nothing is set', hooksPath(plain.sub) === '');

  const up = upstream();
  commit(up, 'gate', { [HOOK_FILE]: HOOK_TEXT });
  const framework = registeredFramework(up);
  register(framework);

  const fresh = project(up);
  const text = await report(fresh);
  ok('a new unwired submodule of the listed framework is wired at session start', hooksPath(fresh.sub) === '.githooks' && pushHookStatus(fresh.sub).status === 'wired', hookLine(text));
  ok('the report says it was wired now, on one line, no !!', /^pre-push gate: wired \(core\.hooksPath set/.test(hookLine(text)) && text.split('\n').filter((l) => /pre-push gate/.test(l)).length === 1, hookLine(text));
  ok('the next start reports it wired', hookLine(await report(fresh)) === 'pre-push gate: wired');
  register(framework, { listed: false });
  ok('an already wired submodule keeps saying wired', hookWiringLine(fresh.root, SUB) === 'pre-push gate: wired');
  register(framework);

  const spelled = project(up, 'https://EXAMPLE.test/owner/framework/');
  const started = performance.now();
  hookWiringLine(spelled.root, SUB);
  const took = Math.round(performance.now() - started);
  ok('host case, a trailing slash and a missing .git are the same origin', hooksPath(spelled.sub) === '.githooks');
  ok(`the step that checks and wires stays inside ${STEP_BUDGET_MS} ms (took ${took} ms)`, took < STEP_BUDGET_MS);
  console.log(`  measured: check and wire took ${took} ms`);

  const configured = project(up);
  git(configured.sub, 'config', 'core.hooksPath', 'mine');
  const kept = hookWiringLine(configured.root, SUB);
  ok('a hooks path someone set is never overwritten, and a verified submodule gets the command', WITH_COMMAND.test(kept) && hooksPath(configured.sub) === 'mine', kept);

  const owned = project(up);
  writeFileSync(resolve(owned.sub, git(owned.sub, 'rev-parse', '--git-path', 'hooks').trim(), 'post-checkout'), HOOK_TEXT);
  const own = hookWiringLine(owned.root, SUB);
  ok('a submodule with its own hook in the git dir is left alone and gets the command', WITH_COMMAND.test(own) && hooksPath(owned.sub) === '', own);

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

  register(framework, { listed: false });
  refused('a framework checkout the maintainer has not listed wires nothing', probe, UNLISTED);
  register(registeredFramework(up), { listed: false });
  refused('a project that recorded itself as the framework wires nothing', probe, UNLISTED);

  register(null);
  refused('no registered framework means not wired', probe);
  register(tmp('kit-pin-no-repo-'));
  refused('a registered framework folder that is no repository means not wired', probe);
  const originless = registeredFramework(up);
  git(originless, 'config', '--unset', 'remote.origin.url');
  register(originless);
  refused('a registered framework with no origin means not wired', probe);
  const mainless = registeredFramework(up);
  git(mainless, 'update-ref', '-d', 'refs/remotes/origin/main');
  register(mainless);
  refused('a framework checkout with no origin/main to judge by means not wired', probe);
  register(probe.sub);
  refused('a framework registered inside the opened project is never read as the trusted value', probe);
  register(framework);

  const base = git(probe.sub, 'rev-parse', 'HEAD').trim();
  const back = () => git(probe.sub, 'checkout', '-q', '-f', base);

  commit(probe.sub, 'own hook', { [HOOK_FILE]: '#!/bin/sh\nexit 1\n' });
  refused('a HEAD the framework does not know is not wired', probe);
  back();

  const side = commit(framework, 'side', { [HOOK_FILE]: '#!/bin/sh\nexit 2\n' });
  git(probe.sub, 'fetch', '-q', framework, 'HEAD');
  git(probe.sub, 'checkout', '-q', side);
  refused('a HEAD the framework knows but does not have on its main is not wired', probe);
  back();

  write(probe.sub, HOOK_FILE, '#!/bin/sh\nexit 3\n');
  refused('a modified hook file is not wired', probe);
  git(probe.sub, 'add', HOOK_FILE);
  refused('a staged hook change is not wired', probe);
  back();

  write(probe.sub, '.githooks/post-checkout', HOOK_TEXT);
  refused('an untracked file among the hooks is not wired', probe);
  const exclude = resolve(probe.sub, git(probe.sub, 'rev-parse', '--git-path', 'info/exclude').trim());
  writeFileSync(exclude, '.githooks/post-checkout\n');
  refused('an ignored file among the hooks is not wired', probe);
  rmSync(join(probe.sub, '.githooks', 'post-checkout'));

  git(probe.sub, 'update-index', '--assume-unchanged', HOOK_FILE);
  write(probe.sub, HOOK_FILE, '#!/bin/sh\nexit 4\n');
  refused('a change the index is told to overlook is not wired', probe);
  git(probe.sub, 'update-index', '--no-assume-unchanged', HOOK_FILE);
  back();

  ok('the same submodule, put back as the framework has it, is wired', /wired \(core/.test(hookWiringLine(probe.root, SUB)) && hooksPath(probe.sub) === '.githooks');

  ok('the host of an scp form is compared without letter case', normalOrigin('git@Example.TEST:owner/framework') === normalOrigin('git@example.test:owner/framework.git'));
  ok('a drive path is compared as written', normalOrigin('D:/Repos/framework') === 'D:/Repos/framework');
} finally {
  cleanup();
}
done();

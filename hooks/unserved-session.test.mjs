#!/usr/bin/env node
// unserved-session (KIT-T2455): a session no hook runs in is told so by the kit commands it still runs.
// Run: node hooks/unserved-session.test.mjs

import { mkdirSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, reporter, script, tmpDir } from './test-harness.mjs';
import { unservedNotice } from './lib/unserved-session.mjs';

const { ok, done } = reporter('unserved-session');
const MINUTE = 60 * 1000;

try {
  const home = tmpDir('kit-unserved-');
  const served = join(home, 'claude-kit-served');
  const env = (session) => ({ CLAUDE_HOME: home, CLAUDE_CODE_SESSION_ID: session });
  const told = (session, now) => unservedNotice({ env: env(session), now });

  ok('a machine whose service has marked nothing is not judged', told('gone') === '');
  mkdirSync(served);
  writeFileSync(join(served, 'watch-since'), '1');
  writeFileSync(join(served, 'heard'), '');
  ok('a session heard from is told nothing', told('heard') === '');
  ok('outside Claude Code nothing is said', told('') === '' && told('../watch-since') === '');
  ok('a session never heard from is told, and to tell the maintainer how to cure it', /KIT GATES OFF in this session/.test(told('gone')));
  ok('it is told to start no agent that writes files (KIT-T2584)', /start no agent that writes files/.test(told('gone', Date.now() + 11 * MINUTE)));
  ok('not again at the next command',told('gone') === '');
  ok('again after a while', /claude --resume/.test(told('gone', Date.now() + 11 * MINUTE)));

  const past = new Date(Date.now() - 11 * MINUTE);
  for (const [name, args] of [['q.mjs', ['file', 'package.json']], ['t.mjs', ['--help']], ['cap.mjs', []]]) {
    utimesSync(join(served, 'told-gone'), past, past);
    const run = script(name, args, tmpDir('kit-unserved-cwd-'), env('gone'));
    ok(`${name} says it on stderr, its own output untouched`, /KIT GATES OFF in this session/.test(run.err) && !/KIT GATES OFF/.test(run.out), JSON.stringify(run));
  }
  ok('a command of a session heard from says nothing of it', !/KIT GATES OFF/.test(script('q.mjs', ['file', 'package.json'], tmpDir('kit-unserved-cwd-'), env('heard')).err));
} finally {
  cleanup();
}
done();

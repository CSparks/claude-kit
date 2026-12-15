#!/usr/bin/env node
// staged-provenance tests (KIT-T1954): the commit gate logs the staged source files no recorded write, committed blob,
// rename source or merge result accounts for, and never blocks on them. Every case that expects silence for a file
// carries a plain-fs control in the same commit, so a check that never ran fails. exit 0 = all pass.

import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import * as h from './test-harness.mjs';
import { gitRoot } from './lib.mjs';
import { readTurnRecords } from './lib/turn-state.mjs';
import { PROVENANCE_SLOT, provenanceCounts } from './lib/staged-provenance.mjs';

const { ok, done } = h.reporter('staged-provenance');
const OVER_CAP_BYTES = (1 << 20) + 1;
const CITED = 'HOD-T045';
const CONTROL = 'control.js';
process.env.CLAUDE_KIT_TURN_STATE = h.tmpDir('kit-provenance-state-');
h.ENV.CLAUDE_KIT_TURN_STATE = process.env.CLAUDE_KIT_TURN_STATE;

const put = (repo, rel, text) => {
  mkdirSync(dirname(join(repo, rel)), { recursive: true });
  writeFileSync(join(repo, rel), text);
};
const add = (repo, ...rels) => h.git(['add', '--', ...rels], repo);
const commitAll = (repo, message) => {
  h.git(['add', '-A'], repo);
  h.git(['commit', '-q', '-m', message], repo);
};
const fresh = () => {
  const repo = h.identify(h.adopted(false));
  h.git(['config', 'core.autocrlf', 'false'], repo);
  put(repo, 'README.md', '# fixture\n');
  commitAll(repo, 'base');
  return repo;
};
const stageControl = (repo) => {
  put(repo, CONTROL, "export const control = 'plain fs';\n");
  add(repo, CONTROL);
};
const gate = (repo, command = `git commit -m ${CITED}`, env = {}) =>
  h.hook('commit-gate.mjs', { tool_name: 'Bash', tool_input: { command }, cwd: repo }, repo, env);
// path -> reason of everything the gate run over `repo` logged.
const reported = (repo) => {
  const last = readTurnRecords(gitRoot(repo), PROVENANCE_SLOT).at(-1);
  return Object.fromEntries((last?.refused || []).map((r) => [r.path, r.reason]));
};
const onlyControl = (repo) => {
  const seen = reported(repo);
  return Object.keys(seen).length === 1 && seen[CONTROL] === 'unrecorded';
};

try {
  {
    const repo = fresh();
    put(repo, 'plain.js', "export const plain = 'written by fs';\n");
    add(repo, 'plain.js');
    const run = gate(repo);
    ok('a source file written by plain fs is reported', reported(repo)['plain.js'] === 'unrecorded');
    ok('the report does not block the commit', run.code === 0);
    ok('the report prints nothing', run.out === '');
    ok('the counts read it back', provenanceCounts(gitRoot(repo)).reasons.unrecorded === 1);
    gate(repo);
    ok('a retried commit of the same bytes counts once', provenanceCounts(gitRoot(repo)).reasons.unrecorded === 1);
  }

  {
    const repo = fresh();
    const content = "export const edited = 'through the tool';\n";
    const rel = 'src/nested/edited.js';
    mkdirSync(dirname(join(repo, rel)), { recursive: true });
    h.hook('pre-write.mjs', { tool_name: 'Write', tool_input: { file_path: join(repo, rel), content } }, repo);
    put(repo, rel, content);
    add(repo, rel);
    stageControl(repo);
    gate(repo);
    ok('an Edit-recorded file in a subfolder is not reported', onlyControl(repo));

    put(repo, rel, content.replace(/\n/g, '\r\n'));
    add(repo, rel);
    gate(repo);
    ok('the recorded content with CRLF endings is not reported', onlyControl(repo));
  }

  {
    const repo = fresh();
    put(repo, 'old.js', "export const moved = 'committed earlier';\n");
    commitAll(repo, 'seed');
    h.git(['mv', 'old.js', 'new.js'], repo);
    stageControl(repo);
    gate(repo);
    ok('a staged rename of committed content is not reported', onlyControl(repo));
  }

  {
    const repo = fresh();
    const body = ['alpha', 'bravo', 'charlie', 'delta', 'echo', 'foxtrot'].map((w) => `// ${w}`).join('\n');
    put(repo, 'draft.js', `${body}\n// committed tail\n`);
    commitAll(repo, 'seed');
    const content = `${body}\n// edited tail\n`;
    h.hook('pre-write.mjs', { tool_name: 'Write', tool_input: { file_path: join(repo, 'draft.js'), content } }, repo);
    put(repo, 'draft.js', content);
    h.git(['mv', '-f', 'draft.js', 'final.js'], repo);
    add(repo, 'final.js');
    stageControl(repo);
    gate(repo);
    ok('a staged rename of Edit-recorded content no commit holds is not reported', onlyControl(repo));
  }

  {
    const repo = fresh();
    const first = "export const version = 'first';\n";
    put(repo, 'lib.js', first);
    commitAll(repo, 'first');
    put(repo, 'lib.js', "export const version = 'second';\n");
    commitAll(repo, 'second');
    put(repo, 'lib.js', first);
    add(repo, 'lib.js');
    stageControl(repo);
    gate(repo);
    ok('a file recovered from an older commit is not reported', onlyControl(repo));

    put(repo, 'lib.js', first.replace(/\n/g, '\r\n'));
    add(repo, 'lib.js');
    gate(repo);
    ok('committed content staged with CRLF endings is not reported', onlyControl(repo));
  }

  {
    const repo = fresh();
    const lines = ['top', 'a', 'b', 'c', 'd', 'e', 'bottom'].map((w) => `// ${w}`);
    const withLine = (from, to) => `${lines.map((l) => (l === `// ${from}` ? `// ${to}` : l)).join('\n')}\n`;
    put(repo, 'both.js', withLine());
    commitAll(repo, 'base file');
    const main = h.git(['symbolic-ref', '--short', 'HEAD'], repo).trim();
    h.git(['checkout', '-q', '-b', 'side'], repo);
    put(repo, 'both.js', withLine('top', 'top of side'));
    commitAll(repo, 'side');
    h.git(['checkout', '-q', main], repo);
    put(repo, 'both.js', withLine('bottom', 'bottom of main'));
    commitAll(repo, 'main');
    h.git(['merge', '-q', '--no-commit', '--no-ff', 'side'], repo);
    stageControl(repo);
    gate(repo);
    ok('a clean auto-merge is not reported', onlyControl(repo));
  }

  {
    const repo = fresh();
    put(repo, 'drift.js', "export const drift = 'staged';\n");
    add(repo, 'drift.js');
    put(repo, 'drift.js', "export const drift = 'on disk';\n");
    gate(repo);
    ok('an unrecorded path whose index differs from its working tree is reported as such', reported(repo)['drift.js'] === 'index-differs');
  }

  {
    const repo = fresh();
    put(repo, 'later.js', "export const later = 'added by the same command';\n");
    gate(repo, `git add -- later.js && git commit -m ${CITED}`);
    ok('a file the same command adds is judged by its working-tree bytes', reported(repo)['later.js'] === 'unrecorded');
  }

  {
    const repo = fresh();
    put(repo, 'gone.js', "export const gone = 'deleted below';\n");
    commitAll(repo, 'seed');
    h.git(['rm', '-q', '--', 'gone.js'], repo);
    put(repo, 'notes.txt', 'not source\n');
    put(repo, 'dist/out.js', "export const out = 'generated';\n");
    put(repo, 'vendored/lib.js', "export const vendored = 'excluded';\n");
    put(repo, 'big.js', 'a'.repeat(OVER_CAP_BYTES));
    put(repo, '.claude-kit-ignore.yaml', 'source-shell-write:\n  - "vendored/**"\n');
    add(repo, 'notes.txt', 'dist/out.js', 'vendored/lib.js', 'big.js');
    stageControl(repo);
    gate(repo);
    ok('deletions, non-source, generated, ignored and oversized files are not reported', onlyControl(repo));
  }

  {
    const repo = fresh();
    stageControl(repo);
    const blocked = gate(repo, 'git commit -m uncited');
    ok('a commit another check refuses is still refused', blocked.code === 2);
    ok('a refused commit logs nothing', readTurnRecords(gitRoot(repo), PROVENANCE_SLOT).length === 0);
  }

  {
    const repo = fresh();
    stageControl(repo);
    const notADir = join(h.tmpDir('kit-provenance-bad-'), 'occupied');
    writeFileSync(notADir, 'a file where the state folder should be\n');
    const run = gate(repo, undefined, { CLAUDE_KIT_TURN_STATE: notADir });
    ok('a logging failure never fails the commit', run.code === 0);
    ok('a logging failure prints nothing', run.out === '');
  }
} finally {
  h.cleanup();
}
done();

// shell-writes (KIT-T1960): the files an adoption call (init-project) writes into a repo that had no .ai/ yet join the
// session's writes ledger, so the adopting session's first commit of them passes without [commit-foreign].
// Run: node hooks/shell-writes-adoption.test.mjs

import { writeFileSync, mkdirSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';

import { ENV, cleanup, git, identify, reporter, repo, tmpDir, hookFile } from '../test-harness.mjs';

const { ok, done } = reporter('shell-writes-adoption');
const CLOCK_GAP_MS = 300;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const COMMAND = 'node claude-kit/scripts/init-project.mjs --here';

try {
  const state = tmpDir('sw-adopt-state-');
  const spawnHook = (name, input, cwd) => spawnSync(process.execPath, [hookFile(name)], {
    input: JSON.stringify(input), cwd, encoding: 'utf8', env: { ...ENV, CLAUDE_KIT_TURN_STATE: state },
  });
  const shell = (d, session, id, action) => {
    spawnHook('shell-writes.mjs', { hook_event_name: 'PreToolUse', session_id: session, tool_use_id: id, tool_input: { command: COMMAND } }, d);
    action();
    return spawnHook('shell-writes.mjs', { hook_event_name: 'PostToolUse', session_id: session, tool_use_id: id, tool_input: { command: COMMAND }, tool_response: {} }, d);
  };
  const gate = (d, session) => {
    const r = spawnHook('commit-gate.mjs', { session_id: session, tool_input: { command: `git -C ${d} commit -m "implements KIT-T1960"` } }, d);
    return { code: r.status, out: `${r.stdout || ''}${r.stderr || ''}` };
  };
  const adopt = (d) => {
    mkdirSync(join(d, '.ai'));
    writeFileSync(join(d, '.claude-project'), 'project: demo\n');
    writeFileSync(join(d, 'AGENTS.md'), '# Project\n');
  };
  const writeAsSession = (d, session, file) => {
    spawnHook('pre-write.mjs', { session_id: session, tool_input: { file_path: join(d, file), content: 'x\n' } }, d);
    writeFileSync(join(d, file), 'x\n');
  };

  const d = identify(repo());
  writeFileSync(join(d, 'theirs.md'), 'not this session\n');
  await sleep(CLOCK_GAP_MS);
  shell(d, 'A', 'i1', () => adopt(d));
  writeAsSession(d, 'A', 'seed.md');

  git(['add', '.claude-project', 'AGENTS.md', 'seed.md'], d);
  let r = gate(d, 'A');
  ok('the files an adoption call wrote into an unadopted repo commit without [commit-foreign]', r.code === 0, r.out.trim());

  git(['add', 'theirs.md'], d);
  r = gate(d, 'A');
  ok('NEGATIVE CONTROL: a file changed outside any session call still blocks and is named', r.code === 2 && r.out.includes('theirs.md') && !r.out.includes('AGENTS.md'), r.out.trim());

  git(['reset', '-q'], d);
  git(['add', '.claude-project', 'AGENTS.md', 'seed.md'], d);
  writeAsSession(d, 'B', 'b-own.md');
  r = gate(d, 'B');
  ok("NEGATIVE CONTROL: another session's commit of the adoption files blocks", r.code === 2 && r.out.includes('AGENTS.md'), r.out.trim());

  const un = repo();
  const before = readdirSync(state).length;
  shell(un, 'A', 'u1', () => writeFileSync(join(un, 'x.js'), 'x\n'));
  ok('a call that leaves the repo unadopted leaves no ledger or stamp behind', readdirSync(state).length === before);
} finally {
  cleanup();
}

done();

#!/usr/bin/env node
// subagent-guide-size.test.mjs — KIT-T2190: the SubagentStart context must reach a subagent whole. The harness saves a longer
// one to a file and shows a 2 KB preview, so a line added past the ceiling is never read.
// Run: node hooks/subagent-guide-size.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, git, hook, reporter } from '../test-harness.mjs';
import { BLOCKS_HIT_RULE } from './lib/blocks-hit.mjs';

// The largest SubagentStart context measured as delivered whole (numbers on KIT-T2190), less headroom.
const LARGEST_SEEN_WHOLE = 9823;
const HEADROOM = 500;
const CEILING = LARGEST_SEEN_WHOLE - HEADROOM;
// Ids of the length the harness gives: the writer-name line carries both.
const AGENT = { session_id: '00000000-1111-2222-3333-444444444444', agent_id: 'a1b2c3d4e5f6a7b8c' };

const { ok, done } = reporter('subagent-guide-size');

const context = (repo) => {
  const run = hook('subagent-gate-guide.mjs', { hook_event_name: 'SubagentStart', agent_type: 'general-purpose', ...AGENT, cwd: repo }, repo);
  return JSON.parse(run.out).hookSpecificOutput.additionalContext;
};
const sized = (added, kind) => {
  const size = Buffer.byteLength(added);
  ok(`${kind}: the context is ${size} bytes, at most ${CEILING}`, size <= CEILING);
};

try {
  const repo = adopted(false);
  const added = context(repo);
  ok('the context is measured with the writer-name line in it', added.includes(`'${AGENT.session_id}|${AGENT.agent_id}'`));
  sized(added, 'plain repo');
  const report = added.indexOf(BLOCKS_HIT_RULE);
  ok('the report line rule comes before the gate guide, so a cut loses it last', report > 0 && report < added.indexOf('REFUSED SHELL SEARCH OR READ'));
  ok('a repo with no Cargo manifest is given no cargo prefix', !added.includes('build-shims'));

  // A Cargo workspace below the root: the whole prefix a foreground cargo call needs, pasted as printed (KIT-T2241).
  const cargo = adopted(false);
  mkdirSync(join(cargo, 'rust'), { recursive: true });
  writeFileSync(join(cargo, 'rust', 'Cargo.toml'), '[workspace]\n');
  git(['add', 'rust/Cargo.toml'], cargo);
  const built = context(cargo);
  const stated = /`(export CLAUDE_KIT_BUILD_WRITER=[^`]+build-shims[^`]+)` \(check build-wrap\)/.exec(built)?.[1] || '';
  ok('a Cargo repo is given the writer name and the PATH shim in one paste-ready prefix', stated.includes(`'${AGENT.session_id}|${AGENT.agent_id}'; export PATH=`), stated);
  const gate = (command) => hook('build-wrap.mjs', { ...AGENT, tool_name: 'Bash', tool_input: { command } }, cargo).code;
  ok('the build gate passes a cargo call and a builds --run behind it, and refuses the cargo call bare',
    !!stated && gate(`${stated} cargo build`) === 0 && gate(`${stated} builds --run "cargo check" --out target/a.txt`) === 0 && gate('cargo build') === 2);
  sized(built, 'Cargo repo');
} finally {
  cleanup();
}
done();

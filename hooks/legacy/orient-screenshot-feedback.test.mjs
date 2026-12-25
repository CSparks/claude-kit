#!/usr/bin/env node
// orient-screenshot-feedback.test.mjs — KIT-T2202: session start names the F12 screenshot folder of a rapid-game project and
// its newest notes. KIT-T2215: it also states the forms the gates accept. Throwaway projects only.
// Run: node hooks/orient-screenshot-feedback.test.mjs

import { mkdirSync, readFileSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from '../test-harness.mjs';
import { screenshotFeedbackLines } from './lib/orient/screenshot-feedback.mjs';

const { ok, done } = reporter('orient-screenshot-feedback');
const FIRST_SECOND = 1_800_000_000;

function project() {
  const root = tmpDir('kit-shots-');
  writeFileSync(join(root, '.gitmodules'), '[submodule "rapid-game"]\n\tpath = rapid-game\n');
  return root;
}

// `age` 0 is the oldest; the stamp follows it so name and file time agree.
function shot(root, age, body) {
  const dir = join(root, 'target', 'shots', 'specimens');
  mkdirSync(dir, { recursive: true });
  const stamp = `20261223T${String(10 + Math.floor(age / 60)).padStart(2, '0')}${String(age % 60).padStart(2, '0')}00Z`;
  const file = join(dir, `game-${stamp}.png.json`);
  writeFileSync(file, typeof body === 'string' ? body : JSON.stringify(body));
  utimesSync(file, FIRST_SECOND + age, FIRST_SECOND + age);
}

try {
  const empty = project();
  const bare = screenshotFeedbackLines(empty).join('\n');
  ok('a missing folder still names the intake path with 0 shots', bare.startsWith('--- SCREENSHOT FEEDBACK') && bare.includes('target/shots/specimens — 0 shots'));

  ok('a project without rapid-game or the folder prints nothing', screenshotFeedbackLines(tmpDir('kit-plain-')).length === 0);

  const noted = project();
  shot(noted, 0, { note: 'oldest note' });
  shot(noted, 1, `\uFEFF${JSON.stringify({ note: 'marked\nby a BOM' })}`);
  shot(noted, 2, { note: null });
  shot(noted, 3, '{ broken');
  shot(noted, 4, { note: 'x'.repeat(400) });
  const lines = screenshotFeedbackLines(noted);
  const text = lines.join('\n');
  ok('the count covers every shot and the newest time is named', text.includes('5 shots, newest 2026-12-23 10:04Z'));
  ok('noted shots list newest first with time and file', text.indexOf('game-20261223T100400Z.png') < text.indexOf('game-20261223T100000Z.png — oldest note'));
  ok('a BOM sidecar is read and its note kept on one line', text.includes('2026-12-23 10:01Z game-20261223T100100Z.png — marked by a BOM'));
  ok('null and unreadable notes are left out', !text.includes('100200Z.png —') && !text.includes('100300Z.png —'));
  ok('a long note is cut', lines.every((l) => l.length < 200));

  const many = project();
  for (let age = 0; age < 300; age += 1) shot(many, age, { note: age % 2 ? `note ${age}` : null });
  let reads = 0;
  const counted = (...args) => { reads += 1; return readFileSync(...args); };
  const crowded = screenshotFeedbackLines(many, { read: counted }).join('\n');
  ok(`of 300 sidecars only the newest few are read (${reads})`, reads <= 10 && crowded.includes('300 shots') && crowded.includes('note 299'));

  const silent = project();
  for (let age = 0; age < 300; age += 1) shot(silent, age, { note: null });
  reads = 0;
  screenshotFeedbackLines(silent, { read: counted });
  ok(`a run of unnoted shots stops at a read ceiling (${reads})`, reads <= 40);

  const repo = adopted(false);
  writeFileSync(join(repo, '.gitmodules'), '[submodule "rapid-game"]\n\tpath = rapid-game\n');
  writeFileSync(join(repo, 'Cargo.toml'), '[workspace]\n');
  shot(repo, 0, { note: 'targets do nothing' });
  const start = hook('orient.mjs', { hook_event_name: 'SessionStart', session_id: 'S-77' }, repo).out;
  ok('session start prints the folder and the note', start.includes('--- SCREENSHOT FEEDBACK') && start.includes('targets do nothing'));
  ok('session start states conflict resolution by Edit', start.includes('A conflict: Edit the markers'));
  ok('session start states the new-module rule', start.includes('Past 600 lines: a new module'));
  const prefix = /`(export CLAUDE_KIT_BUILD_WRITER='S-77\|'[^`]+)` \(check build-wrap\)/.exec(start)?.[1] || '';
  const build = (command) => hook('build-wrap.mjs', { session_id: 'S-77', tool_name: 'Bash', tool_input: { command } }, repo).code;
  ok('build-wrap passes the stated cargo form and refuses the bare call', prefix !== '' && build(prefix) === 0 && build('cargo build') === 2);
} finally {
  cleanup();
}
done();

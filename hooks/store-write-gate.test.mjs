#!/usr/bin/env node
// store-write-gate.test.mjs — the `store-write` check (KIT-T509): a hand Write that CREATES a file
// in a typed .ai store, or writes SESSION.md / a generated view / a hook-owned log, is refused and
// names the command; so is an Edit or Write of an EXISTING item (KIT-D120); templates, config and
// non-store paths pass; the documented exclusions lift it.
// Run: node hooks/store-write-gate.test.mjs

import { spawnSync } from 'node:child_process';
import './lib/under-test.mjs';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { storeWriteViolation } from './lib/store-write-gate.mjs';

const HOOK = fileURLToPath(new URL('./pre-write.mjs', import.meta.url));
let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};

const root = realpathSync.native(mkdtempSync(join(tmpdir(), 'kit-storewrite-')));
const ai = join(root, '.ai');
for (const d of ['tickets', 'decisions', 'notes', 'questions', 'epics', 'requests', 'inbox', 'resolved']) mkdirSync(join(ai, d), { recursive: true });
writeFileSync(join(ai, 'config.yml'), 'roadmap_mode: generated\nids:\n  key: ZZ\n');
writeFileSync(join(ai, 'tickets', 'ZZ-T001-x.md'), '---\nid: ZZ-T001\n---\n');
writeFileSync(join(ai, 'tickets', '_TEMPLATE.md'), 'x');
mkdirSync(join(ai, 'tickets', 'archive'), { recursive: true });
writeFileSync(join(ai, 'tickets', 'archive', 'ZZ-T002-y.md'), '---\nid: ZZ-T002\n---\n');
for (const [dir, name] of [['decisions', 'ZZ-D001-x.md'], ['questions', 'ZZ-Q001-x.md'], ['notes', 'ZZ-N001-x.md'], ['epics', 'ZZ-E001-x.md'], ['requests', 'ZZ-R001-x.md']]) {
  writeFileSync(join(ai, dir, name), '---\nid: x\n---\n');
}
mkdirSync(join(root, 'src'), { recursive: true });
writeFileSync(join(root, 'src', 'tickets.mjs'), 'export {};\n');
spawnSync('git', ['init', '-q'], { cwd: root });
const plain = mkdtempSync(join(tmpdir(), 'kit-storewrite-plain-'));

const run = (file, extra = {}) => spawnSync(process.execPath, [HOOK], {
  input: JSON.stringify({ tool_name: 'Write', tool_input: { file_path: file, content: '# x\n', ...extra } }),
  cwd: root, encoding: 'utf8',
});
const edit = (file) => spawnSync(process.execPath, [HOOK], {
  input: JSON.stringify({ tool_name: 'Edit', tool_input: { file_path: file, old_string: 'ZZ', new_string: 'YY' } }),
  cwd: root, encoding: 'utf8',
});

try {
  const cases = [
    ['a new decision', join(ai, 'decisions', 'ZZ-D009-x.md'), 't decide'],
    ['a new ticket', join(ai, 'tickets', 'ZZ-T009-x.md'), 't new'],
    ['a new note', join(ai, 'notes', 'ZZ-N009-x.md'), 't note'],
    ['a new question', join(ai, 'questions', 'ZZ-Q009-x.md'), 't question'],
    ['a new epic', join(ai, 'epics', 'ZZ-E009-x.md'), 't epic'],
    ['a new request', join(ai, 'requests', 'ZZ-R009-x.md'), 't request'],
    ['a hand inbox capture', join(ai, 'inbox', 'x.md'), 'cap'],
    ['a resolved record', join(ai, 'resolved', 'x.md'), 'cap --done'],
    ['SESSION.md', join(ai, 'SESSION.md'), 't session'],
    ['the board INDEX', join(ai, 'tickets', 'INDEX.md'), 'index-tickets'],
    ['a generated ROADMAP', join(ai, 'ROADMAP.md'), 'index-tickets'],
    ['the agent roster', join(ai, 'agents.jsonl'), 'hook'],
  ];
  for (const [name, file, cmd] of cases) {
    const r = run(file);
    check(`refuses ${name} and names the command`, r.status === 2 && r.stderr.includes(cmd) && r.stderr.includes('store-write'), `(exit ${r.status}) ${r.stderr.slice(0, 120)}`);
  }

  const changes = [
    ['an existing ticket', join(ai, 'tickets', 'ZZ-T001-x.md'), 't status'],
    ['an existing ticket (prose replace verb)', join(ai, 'tickets', 'ZZ-T001-x.md'), 't edit <id> --section'],
    ['an archived ticket', join(ai, 'tickets', 'archive', 'ZZ-T002-y.md'), 't link / t unlink'],
    ['an existing decision', join(ai, 'decisions', 'ZZ-D001-x.md'), 't revise'],
    ['an existing question', join(ai, 'questions', 'ZZ-Q001-x.md'), 't resolve'],
    ['an existing note', join(ai, 'notes', 'ZZ-N001-x.md'), 't notes'],
    ['an existing epic', join(ai, 'epics', 'ZZ-E001-x.md'), 't status'],
    ['an existing request', join(ai, 'requests', 'ZZ-R001-x.md'), 't status'],
  ];
  for (const [name, file, cmd] of changes) {
    for (const [tool, call] of [['Write', run], ['Edit', edit]]) {
      const r = call(file);
      check(`${tool} of ${name} is refused, names ${cmd} and the check id`, r.status === 2 && r.stderr.includes(cmd) && r.stderr.includes('store-write') && r.stderr.includes('KIT-D120'), `(exit ${r.status}) ${r.stderr.slice(0, 120)}`);
    }
  }
  const notesEdit = edit(join(ai, 'tickets', 'ZZ-T001-x.md'));
  check('an Edit confined to an existing ticket Notes is refused and names t notes and t edit --section Notes', notesEdit.status === 2 && notesEdit.stderr.includes('t notes <id>') && /t edit <id> --section Description\|Plan\|Notes/.test(notesEdit.stderr));
  // KIT-T1596: the block names the one verb for the part the Edit touches, id filled in, above the folder's menu.
  const sectioned = join(ai, 'tickets', 'ZZ-T003-z.md');
  writeFileSync(sectioned, '---\nid: ZZ-T003\nstatus: todo\n---\n\n## Description\nwrong sha 6f21f8e\n\n## Acceptance Criteria\n- [ ] one\n\n## Plan\n1. step\n\n## Notes\nnote text\n');
  const editOf = (old_string) => spawnSync(process.execPath, [HOOK], { input: JSON.stringify({ tool_name: 'Edit', tool_input: { file_path: sectioned, old_string, new_string: 'x' } }), cwd: root, encoding: 'utf8' });
  const exactCases = [
    ['a Description line', 'wrong sha 6f21f8e', 'This edit changes Description; run instead: t edit ZZ-T003 --section Description --file'],
    ['the status line', 'status: todo', 'This edit changes frontmatter; run instead: t status ZZ-T003 <state>'],
    ['a criterion', '- [ ] one', 'This edit changes Acceptance Criteria; run instead: t criterion ZZ-T003'],
    ['a Plan step', '1. step', 'This edit changes Plan; run instead: t edit ZZ-T003 --section Plan --file'],
    ['Notes prose', 'note text', 'This edit changes Notes; run instead: t notes ZZ-T003 "<prose>"'],
  ];
  for (const [name, old, line] of exactCases) {
    const r = editOf(old);
    check(`an Edit of ${name} names its one verb with the id, then every verb`, r.status === 2 && r.stderr.includes(line) && r.stderr.includes('Every verb: t status <id>'), `(exit ${r.status}) ${r.stderr.slice(0, 200)}`);
  }
  const whole = spawnSync(process.execPath, [HOOK], { input: JSON.stringify({ tool_name: 'Write', tool_input: { file_path: sectioned, content: '# x\n' } }), cwd: root, encoding: 'utf8' });
  check('control: a Write of the whole item gets the menu only', whole.status === 2 && !whole.stderr.includes('This edit changes') && whole.stderr.includes('Use: t status <id>'));
  const decision = join(ai, 'decisions', 'ZZ-D002-s.md');
  writeFileSync(decision, '---\nid: ZZ-D002\nstatus: accepted\n---\n\n## Notes\nx\n');
  const decisionEdit = spawnSync(process.execPath, [HOOK], { input: JSON.stringify({ tool_name: 'Edit', tool_input: { file_path: decision, old_string: 'status: accepted', new_string: 'status: superseded' } }), cwd: root, encoding: 'utf8' });
  check('control: a decision status Edit gets its own menu (t revise), never the ticket verb', decisionEdit.status === 2 && !decisionEdit.stderr.includes('This edit changes') && decisionEdit.stderr.includes('Use: t revise'));
  check('control: an Edit whose old text is not in the file gets the menu only', !editOf('not in the file').stderr.includes('This edit changes'));
  const tHelp = spawnSync(process.execPath, [fileURLToPath(new URL('../scripts/t.mjs', import.meta.url)), '--help'], { encoding: 'utf8' });
  check('t --help lists the edit verb the block names', /t <new\|note\|notes\|edit\|/.test(tHelp.stdout) && tHelp.stdout.includes('t edit <id> --section Description|Plan|Notes|Body --file <path>') && whole.stderr.includes('t edit <id> --section Description|Plan|Notes|Body --file <path>'));

  for (const doc of ['CLAUDE.md', 'project-template/CLAUDE.snippet.md']) {
    const text = readFileSync(fileURLToPath(new URL(`../${doc}`, import.meta.url)), 'utf8');
    check(`${doc} states a hand Edit of an existing item is refused (KIT-D120), never allowed`, !/stays allowed/.test(text) && /hand Edit of an existing item is refused, KIT-D120/.test(text));
  }
  check('the footer names both exclusion surfaces', /claude-kit-ignore\.yaml/.test(edit(join(ai, 'tickets', 'ZZ-T001-x.md')).stderr) && /claude-kit-ignore-file store-write/.test(edit(join(ai, 'tickets', 'ZZ-T001-x.md')).stderr));

  const allowed = [
    ['an Edit of a non-.ai source file (negative control)', join(root, 'src', 'tickets.mjs'), edit],
    ['a Write of a non-.ai source file (negative control)', join(root, 'src', 'tickets.mjs'), run],
    ['a store template', join(ai, 'tickets', '_TEMPLATE.md')],
    ['config.yml', join(ai, 'config.yml')],
    ['a file outside any store', join(plain, 'decisions', 'x.md')],
    ['a folder named .ai without config.yml', join(plain, '.ai', 'decisions', 'x.md')],
  ];
  for (const [name, file, call = run] of allowed) {
    const r = call(file);
    check(`allows ${name}`, r.status === 0, `(exit ${r.status}) ${r.stderr.slice(0, 120)}`);
  }

  check('the in-source marker lifts the check', run(join(ai, 'notes', 'ZZ-N010-y.md'), { content: '<!-- claude-kit-ignore-file store-write -->\nx\n' }).status === 0);
  writeFileSync(join(root, '.claude-kit-ignore.yaml'), 'store-write:\n  - ".ai/notes/**"\n');
  check('a path glob in .claude-kit-ignore.yaml lifts the check', run(join(ai, 'notes', 'ZZ-N011-z.md')).status === 0);
  check('the glob is per path: decisions stay refused', run(join(ai, 'decisions', 'ZZ-D010-y.md')).status === 2);
  check('the glob lifts an Edit of an existing note too', edit(join(ai, 'notes', 'ZZ-N001-x.md')).status === 0);
  check('the glob is per path: an existing decision Edit stays refused', edit(join(ai, 'decisions', 'ZZ-D001-x.md')).status === 2);

  check('pure: a malformed path fails open', storeWriteViolation('') === null);
} finally {
  rmSync(root, { recursive: true, force: true });
  rmSync(plain, { recursive: true, force: true });
}
console.log(`\nstore-write-gate: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

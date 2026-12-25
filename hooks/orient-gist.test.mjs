// orient, the gist-and-pointer blocks: the token budget (KIT-T071), the SESSION template's state lines (KIT-T2046),
// a publish follow-up's result (KIT-T839) and earlier uncommitted work (KIT-T1553).
// Run: node hooks/orient-gist.test.mjs

import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { finishFollowup, recordFollowup } from '../scripts/publish-followup.mjs';
import { SESSION_GIST_LINES } from './legacy/lib/orient/common.mjs';

import { MS_PER_HOUR, orient } from './orient-harness.mjs';
import { adopted, ageFile, cleanup, fixtureKit, git, identify, isoDaysAgo, project, reporter, tmpDir } from './test-harness.mjs';

const { ok, done } = reporter('orient-gist');

const TOKEN_BUDGET = 1550; // ceiling for one orientation, bill-of-work and read/write blocks included
const CHARS_PER_TOKEN = 3; // conservative char-per-token bound for the budget assertion
const SESSION_LINES = 80; // well beyond the gist cap
const ROADMAP_ITEMS = 56;
const DECISION_COUNT = 15;
const ID_PAD = 2;

try {
  // --- token budget: gist + pointer, never a full dump (KIT-T071) -----------------
  {
    const BUDGET_CHARS = TOKEN_BUDGET * CHARS_PER_TOKEN;
    const tb = project('none', 'TST'); // not the live KIT key, whose real in-flight tickets would list here

    writeFileSync(join(tb, '.ai', 'SESSION.md'),
      Array.from({ length: SESSION_LINES }, (_, i) => `## Step ${i + 1}: do something with the thing`).join('\n'));

    writeFileSync(join(tb, '.ai', 'ROADMAP.md'),
      ['# Roadmap', '', '## Milestone 1', ...Array.from({ length: ROADMAP_ITEMS }, (_, i) => `- item ${i + 1}: work to do here`)].join('\n'));

    mkdirSync(join(tb, '.ai', 'decisions'), { recursive: true });
    for (let i = 1; i <= DECISION_COUNT; i++) {
      const id = `D-0${String(i).padStart(ID_PAD, '0')}`;
      writeFileSync(join(tb, '.ai', 'decisions', `${id}.md`),
        `---\nid: ${id}\ntitle: decision number ${i} about some architectural thing\n---\n`);
    }

    writeFileSync(join(tb, '.ai', 'lineage.yml'),
      'relations:\n  - name: rapid-game\n    role: engine\n    note: shared Rust core\n' +
      '  - name: gta7\n    role: ancestor\n    note: public MIT fork\n' +
      '  - name: mmo-rts\n    role: sibling\n    note: another consumer\n' +
      '  - name: rapid-rust\n    role: dead\n    note: retired\n' +
      '  - name: wordslide-codex\n    role: parent\n    note: org root\n');

    // A fresh capability table: the STALE-models line is clock-driven and must not decide the budget.
    const r = orient({}, tb, { CLAUDE_KIT_LADDER_ROOT: fixtureKit(isoDaysAgo(0)) });

    // The Repo: line is the test's own temp path, whose length depends on where the suite runs.
    const content = r.out.replace(/^Repo: .*\n/m, '');
    ok(`orient KIT-T071: output is within the token budget (≤${TOKEN_BUDGET} tokens): ${content.length} of ${BUDGET_CHARS} chars`, content.length <= BUDGET_CHARS);
    ok('orient KIT-T071: ORIENTATION header is present', /ORIENTATION/.test(r.out));
    ok('orient KIT-D132: every session states it needs a bill of work, that a clear or resume forgets prior asks, and that OPEN lists are not orders', /BILL OF WORK REQUIRED/.test(r.out) && /dictates or signs off a bill of work/.test(r.out) && /After a clear or resume you remember no prior ask/.test(r.out) && /never orders to dispatch/.test(r.out) && !/pull and dispatch/.test(r.out));
    ok('orient KIT-T071: SESSION resume gist is present (first lines)', r.out.includes('## Step 1:'));
    ok('orient KIT-T071: SESSION full pointer is present', r.out.includes('read .ai/SESSION.md'));
    ok('orient KIT-T071: ROADMAP gist is present (milestone header)', r.out.includes('## Milestone 1'));
    ok('orient KIT-T071: ROADMAP full pointer is present', r.out.includes('head .ai/ROADMAP.md'));
    ok('orient KIT-T071: decisions gist lists recent ids', r.out.includes('D-015') || r.out.includes('D-010'));
    ok('orient KIT-T071: decisions overflow pointer names a q command that exists (KIT-T1464)', /\+\d+ more — q recent 30d|… \(\+\d+ lines\) — `q recent 30d`/.test(r.out) && !r.out.includes('q decisions'));
    ok('orient KIT-T071: lineage collapsed to pointer (no full dump)', r.out.includes('lineage.yml'));
    ok('orient KIT-T071: lineage does not dump all relation details inline', !r.out.includes('[engine] rapid-game'));
    ok('orient KIT-T071: SESSION does not dump all 80 lines', !r.out.includes('## Step 80:'));
    ok('orient KIT-T071: ROADMAP does not dump all 60 items', !r.out.includes('item 56:'));
  }

  // --- a SESSION.md started from the kit template shows its state lines, not the fixed heading (KIT-T2046) ---------
  {
    const template = readFileSync(new URL('../project-template/.ai/SESSION.md', import.meta.url), 'utf8');
    const goal = '## Goal (this session)';
    const entries = Array.from({ length: SESSION_LINES }, (_, i) => `- [2026-12-17 ${String(i % 24).padStart(ID_PAD, '0')}:00] landed e61757${i} "Decode time per coder mode on 45 archives: the coding loop is 83% of numeric and 87% of text decode…" (PC-D024): pushed`);
    const tb = project('none', 'TST');
    writeFileSync(join(tb, '.ai', 'SESSION.md'), template.replace(goal, `${goal}\n\n${entries.join('\n')}`));
    const out = orient({}, tb).out;
    const block = (out.split('--- .ai/SESSION.md')[1] || '').split('\n---')[0].split('\n').slice(1);
    const gist = block.filter((l) => l.trim() && !l.startsWith('  … ')).join('\n');
    const headingGist = template.split('\n').slice(0, SESSION_GIST_LINES).join('\n');
    ok('orient KIT-T2046: the newest dated state line is shown whole', gist.startsWith(`${entries[0]}\n`));
    ok('orient KIT-T2046: the template heading text is not shown', !/Working memory for the active task|Updated: <YYYY|## Goal \(this session\)/.test(gist));
    ok(`orient KIT-T2046: the gist takes no more bytes than the heading did: ${Buffer.byteLength(gist)} of ${Buffer.byteLength(headingGist)}`, Buffer.byteLength(gist) <= Buffer.byteLength(headingGist));
    ok('orient KIT-T2046: the pointer to the whole file stays', block.some((l) => l.includes('read .ai/SESSION.md')));

    // A SESSION.md that `t session` created has no template heading: its gist is the first lines, as before.
    const own = project('none', 'TST');
    writeFileSync(join(own, '.ai', 'SESSION.md'), `# SESSION\n\n${entries.join('\n')}\n`);
    const ownBlock = (orient({}, own).out.split('--- .ai/SESSION.md')[1] || '').split('\n---')[0].split('\n').slice(1);
    const ownGist = ownBlock.filter((l) => l.trim() && !l.startsWith('  … '));
    ok('orient KIT-T2046: a file with no template heading shows its first lines whole, as before', ownGist.join('\n') === ['# SESSION', ...entries.slice(0, SESSION_GIST_LINES - 2)].join('\n'));
  }

  // --- the result of a two-phase publish's follow-up shows at orient (KIT-T839) ---------
  {
    const o = adopted(false);
    const runtime = tmpDir('orient-runtime-');
    const quiet = orient({}, o, { CLAUDE_KIT_RUNTIME: runtime });
    ok('orient KIT-T839: no follow-up record, no follow-up line', !quiet.out.includes('PUBLISH FOLLOW-UP'));
    recordFollowup(runtime, { sha: 'abc1234', files: ['scripts/a.test.mjs', 'scripts/b.test.mjs'], pid: 1 });
    finishFollowup(runtime, { failed: ['scripts/b.test.mjs'] });
    const failed = orient({}, o, { CLAUDE_KIT_RUNTIME: runtime });
    ok('orient KIT-T839: a failed follow-up is shown as blocking the next publish', failed.out.includes('!! PUBLISH FOLLOW-UP FAILED (blocks the next publish): scripts/b.test.mjs'));
    finishFollowup(runtime, { failed: [] });
    const passed = orient({}, o, { CLAUDE_KIT_RUNTIME: runtime });
    ok('orient KIT-T839: a passed follow-up is shown without the alarm', passed.out.includes('PUBLISH FOLLOW-UP passed') && !passed.out.includes('!! PUBLISH FOLLOW-UP'));
  }

  // --- earlier uncommitted work older than a day is listed with its age (KIT-T1553) ---------
  {
    const o = identify(adopted(false));
    mkdirSync(join(o, 'src'));
    writeFileSync(join(o, 'src', 'kept.rs'), 'pub fn kept() {}\n');
    git(['add', '-A'], o);
    git(['commit', '-q', '-m', 'seed'], o);
    const quiet = orient({}, o);
    ok('orient KIT-T1553: a checkout with no untracked source file or stash lists nothing', !quiet.out.includes('EARLIER UNCOMMITTED WORK'));
    writeFileSync(join(o, 'src', 'through_class.rs'), 'pub fn through_class() {}\n');
    writeFileSync(join(o, 'src', 'fresh.rs'), 'pub fn fresh() {}\n');
    writeFileSync(join(o, 'notes.txt'), 'not source\n');
    ageFile(join(o, 'src', 'through_class.rs'), 3);
    writeFileSync(join(o, 'src', 'kept.rs'), 'pub fn kept() { 1 }\n');
    const threeDaysAgo = new Date(Date.now() - 3 * 24 * MS_PER_HOUR).toISOString();
    execFileSync('git', ['stash', 'push', '-q', '-m', 'roadbugs-chain-class', '--', 'src/kept.rs'], { cwd: o, env: { ...process.env, GIT_COMMITTER_DATE: threeDaysAgo, GIT_AUTHOR_DATE: threeDaysAgo } });
    const listed = orient({}, o).out;
    ok('orient KIT-T1553: an untracked source file older than a day is listed with its age', /untracked src\/through_class\.rs \(3d old\)/.test(listed));
    ok('orient KIT-T1553: a stash older than a day is listed with its age and its message', /stash stash@\{0\} \(3d old\): .*roadbugs-chain-class/.test(listed));
    const block = listed.split('--- EARLIER UNCOMMITTED WORK')[1].split('\n---')[0];
    ok('orient KIT-T1553: a fresh untracked file and a non-source file are not listed', !block.includes('fresh.rs') && !block.includes('notes.txt'));
    ok('orient KIT-T1553: the block says to read each and never rebuild it', /Read each before building beside it/.test(listed));
  }
} finally {
  cleanup();
}

done();

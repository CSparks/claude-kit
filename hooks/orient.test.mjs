// orient (SessionStart orientation): standing-decision scope filtering (KIT-T046), SESSION
// staleness and the zombie-`doing` banner (KIT-T062 / KIT-T028), and the gist+pointer token
// budget (KIT-T071). Run: node hooks/orient.test.mjs

import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { SESSION_GIST_LINES } from './lib/orient/common.mjs';
import { RULES_APART_ENV } from './lib/rule-block.mjs';
import { basename, join } from 'node:path';
import { finishFollowup, recordFollowup } from '../scripts/publish-followup.mjs';

import {
  adopted, ageFile, cleanup, fixtureKit, git, hook, identify, isoDaysAgo, project, reporter, repo, tmpDir, TMP_REG,
} from './test-harness.mjs';

const { ok, done } = reporter('orient');
// Every orientation runs as the registered SessionStart entry does (`--rules-apart`: the standing rules are their own
// message), with no kit store (the live kit decisions it would replay are kit-decisions.test.mjs's) and no
// machine-level data-sync alert. The harness reads process.env once at import, so these go to each spawn.
const ISOLATED = {
  [RULES_APART_ENV]: '1',
  CLAUDE_KIT_BUG_STORE: join(tmpDir('orient-no-kit-'), 'none'),
  CLAUDE_KIT_DATA_SYNC_HOME: tmpDir('orient-no-sync-alert-'),
};
const orient = (payload, cwd, env) => hook('orient.mjs', payload, cwd, { ...ISOLATED, ...env });

const STALE_SESSION_DAYS = 6; // backdates SESSION before its repo's last commit
const MS_PER_MINUTE = 60 * 1000;
const MS_PER_HOUR = 60 * MS_PER_MINUTE;
const STALE_DOING_HOURS = 4; // past the hook's 2 h threshold
const FRESH_MINUTES = 10;
const TOKEN_BUDGET = 1550; // ceiling for one orientation, bill-of-work and read/write blocks included
const CHARS_PER_TOKEN = 3; // conservative char-per-token bound for the budget assertion
const SESSION_LINES = 80; // well beyond the gist cap
const ROADMAP_ITEMS = 56;
const DECISION_COUNT = 15;
const ID_PAD = 2;

try {
  // --- standing-decision scope filter (KIT-T046) ---------------------------------
  {
    const o = adopted(false);
    mkdirSync(join(o, '.ai', 'decisions'), { recursive: true });
    writeFileSync(join(o, '.ai', 'decisions', 'D-001.md'), '---\nid: D-001\ntitle: out-of-scope worldgen rule\nstanding: true\nscope: worldgen\n---\n');
    writeFileSync(join(o, '.ai', 'decisions', 'D-002.md'), '---\nid: D-002\ntitle: parser files rule\nstanding: true\npaths: src/parser/*\n---\n');
    writeFileSync(join(o, '.ai', 'decisions', 'D-003.md'), '---\nid: D-003\ntitle: global invariant\nstanding: true\n---\n');
    mkdirSync(join(o, 'src', 'parser'), { recursive: true });
    writeFileSync(join(o, 'src', 'parser', 'lex.ts'), 'export const t = 1;\n');
    // stage so porcelain reports the FILE path (untracked dirs collapse to `?? src/`,
    // which no paths-glob can match)
    git(['add', '-A'], o);
    const r = orient({}, o);
    ok('orient: in-scope (paths glob) standing decision surfaces', r.out.includes('D-002'));
    ok('orient: scope-less standing decision always surfaces', r.out.includes('D-003'));
    ok('orient: out-of-scope standing decision collapses to a scope pointer',
      r.out.includes('+1 more standing decision(s) out of scope (scopes: worldgen)'));
    const standingSection = r.out.split('--- STANDING')[1].split('\n---')[0];
    ok('orient: standing section itself omits the out-of-scope decision', !standingSection.includes('D-001'));
  }

  // --- a retired agent's handoff on an open ticket, with no successor, is listed (KIT-T718) ---------
  {
    const o = adopted(false);
    mkdirSync(join(o, '.ai', 'tickets'), { recursive: true });
    const ticket = (id, status) => writeFileSync(join(o, '.ai', 'tickets', `${id}-work.md`), `---\nid: ${id}\ntitle: open work\nstatus: ${status}\n---\n\n## Notes\n\n### Handoff agent-retired-1\n- Jobs: j-1 (landed)\n- State: fw2 queued green\n- Next: draft fw3\n- Files: src/a.rs\n\n## History\n`);
    ticket('T-901', 'doing');
    ticket('T-902', 'review');
    const rows = [{ ts: new Date().toISOString(), id: 'agent-retired-1', status: 'done', scope: 'p:implementer', tickets: ['T-901', 'T-902'] }];
    writeFileSync(join(o, '.ai', 'agents.jsonl'), rows.map((x) => JSON.stringify(x)).join('\n') + '\n');
    git(['add', '-A'], o);
    const r = orient({}, o);
    ok('orient KIT-T718: the retired agent is listed on its open ticket with the handoff lines', /RETIRED WITH HANDOFF: T-901 \(agent-retired-1 \[[^\]]+\]\)/.test(r.out) && r.out.includes('Next: draft fw3') && r.out.includes('State: fw2 queued green'));
    ok('orient KIT-T718: a ticket already in review is not listed', !r.out.includes('T-902 (agent-retired-1)'));
    const later = { ts: new Date(Date.now() + MS_PER_MINUTE).toISOString(), id: 'agent-successor', status: 'in-flight', scope: 'p:implementer', tickets: ['T-901'] };
    writeFileSync(join(o, '.ai', 'agents.jsonl'), [...rows, later].map((x) => JSON.stringify(x)).join('\n') + '\n');
    ok('orient KIT-T718: a dispatch citing the ticket after the retirement clears the warning', !orient({}, o).out.includes('ended workers left work open'));
    ok('orient KIT-D132: the open handoff is listed under OPEN, awaiting a bill of work, with no order to dispatch', /OPEN, awaiting a bill of work: ended workers left work open/.test(r.out) && !/DISPATCH NOW|no maintainer input/.test(r.out));
  }

  // --- directives without a test are listed (KIT-T554) ---------------------------
  {
    const o = adopted(false);
    mkdirSync(join(o, '.ai', 'decisions'), { recursive: true });
    writeFileSync(join(o, '.ai', 'decisions', 'D-010-bare.md'), '---\nid: D-010\ntitle: bare directive rule\ndirective: true\n---\n');
    writeFileSync(join(o, '.ai', 'decisions', 'D-011-gone.md'), '---\nid: D-011\ntitle: directive naming a missing test\ndirective: true\nenforced_by:\n  - tests/gone.test.mjs\n---\n');
    mkdirSync(join(o, 'tests'), { recursive: true });
    writeFileSync(join(o, 'tests', 'rule.test.mjs'), '// test\n');
    writeFileSync(join(o, '.ai', 'decisions', 'D-012-held.md'), '---\nid: D-012\ntitle: enforced directive rule\ndirective: true\nenforced_by: [tests/rule.test.mjs]\n---\n');
    git(['add', '-A'], o);
    const r = orient({}, o);
    ok('orient: a directive with no enforced_by is listed', r.out.includes('DIRECTIVES WITHOUT A TEST') && r.out.includes('D-010'));
    ok('orient: a directive naming a missing test is listed with the path', r.out.includes('D-011') && r.out.includes('tests/gone.test.mjs'));
    const listed = r.out.split('--- DIRECTIVES WITHOUT A TEST')[1].split('\n---')[0];
    ok('orient: control, an enforced directive is not in that list', !listed.includes('D-012'));
  }

  const clean = adopted(false);
  ok('orient: adopted repo emits orientation', /ORIENTATION/.test(orient({ hook_event_name: 'SessionStart' }, clean).out));
  {
    // KIT-T254: the retrieval ritual leads the orientation — placement IS the fix, so a
    // regression that demotes it below the content sections must fail loudly here.
    const o = orient({ hook_event_name: 'SessionStart' }, clean).out;
    const ritual = o.indexOf('RETRIEVAL FIRST');
    ok('orient: RETRIEVAL FIRST block present', ritual >= 0 && o.includes('q recent') && o.includes('CHOICES.toml'));
    ok('orient: RETRIEVAL FIRST precedes all content sections', ritual >= 0 && ritual < o.indexOf('--- Recent commits'));
    const head = o.slice(0, o.indexOf('--- Recent commits'));
    const habits = [/the Read tool, never cat\/sed\/head\/tail/, /A \.ai\/ item: q show <id> \[<id> \.\.\.\]/, /the Write tool, never a heredoc or redirect/,
      /one refused segment throws away the whole batched call/, /--draft <file\.json>\) until PASS/];
    ok('orient KIT-T2157: how to read, write and dry-run stands before the first content section', habits.every((h) => h.test(head)));
  }
  ok('orient: non-adopted repo is silent', orient({}, repo()).out.trim() === '');
  {
    // KIT-T406: a project that is a configured game for a machine-level device is told the
    // device exists and which kit script drives it; any other project sees no block.
    const g = adopted(false);
    writeFileSync(join(g, '.ai', 'config.yml'), 'deck:\n  name: Rig Game\n  bin: rig\n  cargo: [--bin, rig]\n');
    writeFileSync(TMP_REG, JSON.stringify({ projects: { [basename(g)]: g } }));
    const deckJson = join(tmpDir('kit-deck-'), 'steamdeck.json');
    writeFileSync(deckJson, JSON.stringify({ host: '10.1.2.3', user: 'deck', key: '~/.ssh/steamdeck' }));
    const env = { CLAUDE_KIT_STEAMDECK: deckJson, CLAUDE_KIT_DECK_HOME: tmpDir('kit-deck-home-') };
    const withDeck = orient({ hook_event_name: 'SessionStart' }, g, env).out;
    const block = (withDeck.split('--- DEVICES / DEPLOY TARGETS')[1] || '').split('\n---')[0];
    ok('orient KIT-T406: a configured game gets the device line with host and deploy command',
      block.includes('deck@10.1.2.3') && block.includes(`deck-deploy.mjs ${basename(g)}`) && block.includes('last-run.log'));
    ok('orient KIT-T406: the device block stays tiny', block.trim().length < 400);
    ok('orient KIT-T406: a project with no deck: block gets no device block',
      !orient({ hook_event_name: 'SessionStart' }, clean, env).out.includes('DEVICES / DEPLOY TARGETS'));
    ok('orient KIT-T406: a missing device config is silent',
      !orient({ hook_event_name: 'SessionStart' }, g, { CLAUDE_KIT_STEAMDECK: join(deckJson, 'nope.json') }).out.includes('DEVICES / DEPLOY TARGETS'));
  }

  {
    // KIT-T1880: a claude-kit-data push that did not land stays visible each session until one lands.
    const alertHome = tmpDir('orient-sync-alert-');
    const env = { CLAUDE_KIT_DATA_SYNC_HOME: alertHome };
    ok('orient KIT-T1880: no pending data-sync alert, no line',
      !orient({ hook_event_name: 'SessionStart' }, clean, env).out.includes('DATA SYNC FAILED'));
    writeFileSync(join(alertHome, 'alert.txt'), '2026-12-09T00:00:00Z DATA SYNC FAILED (conflict): 3 commit(s) NOT on the remote. Files: a.md.\n');
    const shown = orient({ hook_event_name: 'SessionStart' }, clean, env).out;
    ok('orient KIT-T1880: a pending data-sync alert is listed as a warning with its files', shown.includes('!! 2026-12-09T00:00:00Z DATA SYNC FAILED (conflict)') && shown.includes('Files: a.md.'));
  }

  // --- SESSION staleness: one line, only when stale (KIT-T062) --------------------
  {
    const so = project('required');
    writeFileSync(join(so, 'f.txt'), 'x\n');
    git(['add', '-A'], so);
    git(['commit', '-q', '-m', 'KIT-T062 seed'], so);
    const sess = join(so, '.ai', 'SESSION.md');
    writeFileSync(sess, '# SESSION\nfresh\n'); // written AFTER the commit → current
    let r = orient({}, so);
    ok('orient: a SESSION newer than the last commit is NOT flagged stale (KIT-T062)', !r.out.includes('SESSION.md is STALE'));
    ageFile(sess, STALE_SESSION_DAYS);
    r = orient({}, so);
    ok('orient: a SESSION older than the last commit is flagged stale, one line (KIT-T062)',
      r.out.includes('SESSION.md is STALE') && /STALE \(\d+d/.test(r.out));
  }

  // --- zombie `doing` banner (KIT-T028) ------------------------------------------
  {
    const doingFm = (id, updatedIso) => `---\nid: ${id}\ntitle: a doing ticket\nstatus: doing\nupdated: ${updatedIso}\n---\n`;
    const staleTs = new Date(Date.now() - STALE_DOING_HOURS * MS_PER_HOUR).toISOString();
    const freshTs = new Date(Date.now() - FRESH_MINUTES * MS_PER_MINUTE).toISOString();

    const staleProj = project('required');
    writeFileSync(join(staleProj, '.ai', 'tickets', 'KIT-T702-y.md'), doingFm('KIT-T702', staleTs));
    const r = orient({}, staleProj);
    ok('orient: stale `doing` emits !! ZOMBIE DOING banner (KIT-T028)',
      r.code === 0 && r.out.includes('!! ZOMBIE DOING') && r.out.includes('KIT-T702'));

    const freshProj = project('required');
    writeFileSync(join(freshProj, '.ai', 'tickets', 'KIT-T704-w.md'), doingFm('KIT-T704', freshTs));
    const rf = orient({}, freshProj);
    ok('orient: fresh `doing` ticket does NOT emit zombie banner (KIT-T028)',
      rf.code === 0 && !rf.out.includes('ZOMBIE DOING'));
  }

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

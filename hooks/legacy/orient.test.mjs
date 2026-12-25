// orient (SessionStart orientation): standing-decision scope filtering (KIT-T046), the retired-handoff and
// untested-directive lists, and the blocks that lead the output. Session state is orient-session-state.test.mjs,
// the gists and budget orient-gist.test.mjs.
// Run: node hooks/orient.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { MS_PER_MINUTE, orient } from '../orient-harness.mjs';
import { adopted, cleanup, git, reporter, repo } from '../test-harness.mjs';

const { ok, done } = reporter('orient');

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
} finally {
  cleanup();
}

done();

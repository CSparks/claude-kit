// KIT-T1700, KIT-T1730: the `q gates question --draft` dry run judges the same project store the live question-grounded gate reads
// and says which one. Where there is no project store the live gate judges nothing, so the dry run reports the grounding check as
// skipped and the other gates decide the exit code.
// Run: node hooks/question-draft-store.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { TMP_REG, cleanup, repo, reporter, script, tmpDir } from './test-harness.mjs';
import { LONG_SUMMARY, option, question, storeWithDecisions } from './question-gates-fixture.mjs';
import { runGates } from '../scripts/q-gates.mjs';

const { ok, done } = reporter('question-draft-store');
const REFUSED = 2;
const UNUSABLE = 1;
const TICKET = 'FQD-T176';
const SKIP = /question-grounded SKIPPED[^\n]*no project store/;

process.env.CLAUDE_KIT_REGISTRY = TMP_REG;
process.env.CLAUDE_KIT_UNBOUNDED_AI = '';

const skipped = (r) => r.code === 0 && SKIP.test(r.out) && /PASS/.test(r.out) && !/BLOCKED/.test(r.out);

try {
  const root = storeWithDecisions();
  writeFileSync(join(root, '.ai', 'tickets', `${TICKET}-gpu-tests-settle.md`),
    `---\nid: ${TICKET}\ntitle: GPU tests wait for the render to settle through one shared helper\ntype: bug\nstatus: todo\n---\n\n## Description\nOne helper.\n`);

  const workDir = tmpDir('qdraft-work-');
  const bare = tmpDir('qdraft-bare-');
  const draftFile = (name, label, summary = LONG_SUMMARY) => {
    const file = join(workDir, name);
    const questions = [question('Which work comes next for the harbour scene?', 'Next', [option(`(Recommended) ${label}`, 'Moves the tests onto it, for example the 12 harbour checks.'), option('Leave it', 'Nothing changes, so the 12 harbour checks stay where they are.')])];
    writeFileSync(file, JSON.stringify({ summary, questions }));
    return file;
  };
  const dry = async (args, opts) => {
    let out = '';
    let err = '';
    const code = await runGates(['question', '--draft', ...args], { ...opts, out: { write: (s) => { out += s; } }, err: { write: (s) => { err += s; } } });
    return { code, out, err };
  };

  const shares = draftFile('shares.json', 'Settle helper migration');
  const hit = await dry([shares], { root });
  ok('a draft whose option label shares two stems with an open ticket fails the dry run and names the ticket', hit.code === REFUSED && hit.out.includes(TICKET) && hit.out.includes('question-grounded-gate'));

  const clean = await dry([draftFile('clean.json', 'Pick the harbour palette')], { root });
  ok('control: a label sharing no stems with the store passes, and the run names the store it judged', clean.code === 0 && /PASS/.test(clean.out) && clean.out.includes(`grounding judged against the store of`));
  ok('the judged-store line counts the open ticket and the decisions in force', /\d+ decisions in force, 1 open tickets/.test(clean.out));

  const none = await dry([shares], { root: bare });
  ok('a directory with no git root and no store passes, and says the grounding check was skipped', skipped(none), none.out + none.err);

  const thirdParty = await dry([shares], { root: repo() });
  ok('a third-party git root with no .ai passes, and says the grounding check was skipped', skipped(thirdParty), thirdParty.out + thirdParty.err);

  const brief = await dry([draftFile('brief.json', 'Settle helper migration', 'Too short.')], { root: bare });
  ok('a skipped grounding check never hides another failure', brief.code === REFUSED && SKIP.test(brief.out) && brief.out.includes('== question-brief'), brief.out);

  const missing = await dry([shares], { root: join(bare, 'no-such-folder') });
  ok('a directory that does not exist is unusable input, never a pass', missing.code === UNUSABLE && /not a directory/.test(missing.err) && !/PASS/.test(missing.out), missing.out + missing.err);

  const cli = (extra) => script('q.mjs', ['gates', 'question', '--draft', shares, ...extra], bare);
  const dataRepo = repo();
  const catchAll = join(dataRepo, 'unbounded');
  mkdirSync(join(catchAll, '.ai'), { recursive: true });
  writeFileSync(join(catchAll, '.ai', 'config.yml'), 'ids:\n  key: "UNB"\n');
  const unbounded = cli(['--root', catchAll]);
  ok('q --root on a store folder inside a data repo with no top .ai passes with the skip note', skipped(unbounded), unbounded.out + unbounded.err);
  const rooted = cli(['--root', root]);
  ok('q --root judges the named project from any directory: the ticket match fails the dry run', rooted.code === REFUSED && rooted.out.includes(TICKET) && !/no project store/.test(rooted.out), rooted.out + rooted.err);
  const unrooted = cli([]);
  ok('control: the same CLI call with no project at the cwd passes with the skip note, naming no ticket', skipped(unrooted) && !unrooted.out.includes(TICKET), unrooted.out + unrooted.err);

  const separate = await dry([shares], { root: bare, cwd: root });
  ok('the gates run in the cwd, not the store root: the live hook reads the git root of its own directory', separate.code === REFUSED && separate.out.includes(TICKET));
} finally {
  cleanup();
}
done();

// KIT-T1700: the `q gates question --draft` dry run judges the same project store the live question-grounded gate reads, says which
// store it judged, and refuses a directory with no project store instead of passing without reading anything.
// Run: node hooks/question-draft-store.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, reporter, script, tmpDir } from './test-harness.mjs';
import { LONG_SUMMARY, option, question, storeWithDecisions } from './question-gates-fixture.mjs';
import { runGates } from '../scripts/q-gates.mjs';

const { ok, done } = reporter('question-draft-store');
const REFUSED = 2;
const TICKET = 'FQD-T176';

try {
  const root = storeWithDecisions();
  writeFileSync(join(root, '.ai', 'tickets', `${TICKET}-gpu-tests-settle.md`),
    `---\nid: ${TICKET}\ntitle: GPU tests wait for the render to settle through one shared helper\ntype: bug\nstatus: todo\n---\n\n## Description\nOne helper.\n`);

  const workDir = tmpDir('qdraft-work-');
  const bare = tmpDir('qdraft-bare-');
  const draftFile = (name, label) => {
    const file = join(workDir, name);
    const questions = [question('Which work comes next for the harbour scene?', 'Next', [option(`(Recommended) ${label}`, 'Moves the tests onto it, for example the 12 harbour checks.'), option('Leave it', 'Nothing changes, so the 12 harbour checks stay where they are.')])];
    writeFileSync(file, JSON.stringify({ summary: LONG_SUMMARY, questions }));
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
  ok('a directory with no project store is refused, never passed: the grounding gates read nothing there', none.code === REFUSED && /no project store/.test(none.out) && !/PASS/.test(none.out));

  const cli = (extra) => script('q.mjs', ['gates', 'question', '--draft', shares, ...extra], bare);
  const rooted = cli(['--root', root]);
  ok('q --root judges the named project from any directory: the ticket match fails the dry run', rooted.code === REFUSED && rooted.out.includes(TICKET) && !/no project store/.test(rooted.out), rooted.out + rooted.err);
  const unrooted = cli([]);
  ok('control: the same CLI call with no project at the cwd is refused for lack of a store', unrooted.code === REFUSED && /no project store/.test(unrooted.out) && !/PASS/.test(unrooted.out));

  const separate = await dry([shares], { root: bare, cwd: root });
  ok('the gates run in the cwd, not the store root: the live hook reads the git root of its own directory', separate.code === REFUSED && separate.out.includes(TICKET));
} finally {
  cleanup();
}
done();

// decision-clauses (KIT-T1799): a Decision paragraph is cut at a clause number that STARTS a clause (at the start of the text or
// after a sentence, a semicolon or a comma, and the next number in the run), never at a reference inside a sentence such as
// "clause (3) of GG-D083" or "supersedes GG-D109 (2)".
// Run: node hooks/decision-clauses.test.mjs

import { reporter } from './test-harness.mjs';
import { decisionClauses, numberedClauses, indexClauses } from './lib/question-clause-grounding.mjs';

const { ok, done } = reporter('decision-clauses');

// GG-D087's Decision paragraph as recorded: clause (1) holds "clause (3) of GG-D083 and clause (3) of GG-D085".
const D087 = '**Decision:** (1) Song mode shows no CC and no pitch bend lanes. CC and pitch bend events are scene data, stored on the scene\'s tracks, visible where scene timeline data is visible, never in a Song-mode view. This supersedes clause (3) of GG-D083 and clause (3) of GG-D085. The Song-mode automation button stays as GG-D047 has it; the plan\'s step that enables it, and its Song-mode role-lane rows for CC, are dropped. '
  + '(2) The generator holds Song variables only; the scene holds all timeline data (notes, CC, bends, lanes), some of it exclusive to generative mode (GG-D068). '
  + '(3) Whether a hit counts as an anchor for Chance is not a constant: it depends on Song or Scene parameters. A parameter is added in the proper layer (GG-D084): a Song knob that drives it, snapshotted into each scene. The weight-3 constant in the chance code is replaced by it. '
  + '(4) CC goes to the pitched roles only (Bass, Harmony, Melody) on tracks whose machine lists the CC. '
  + '(5) Hand-drawn CC lanes in existing projects send CC once delivery lands, no opt-in flag; a release-note line is enough. '
  + '(6) Stamp turns generated CC entries into editable ones, as Stamp already does for scenes (GG-D047).\n\n**Why:** because';

const D114 = '**Decision:** (1) Adding a chair changes what Song mode plays, as the summary says: it supersedes GG-D109 (2) and GG-D110 (2) for Song mode. (2) Scene mode never changes from a chair edit.';

try {
  const d087 = numberedClauses(D087);
  ok('GG-D087 reads as its six clauses, numbered 1 to 6', d087.length === 6 && d087.map((c) => c.n).join() === '1,2,3,4,5,6');
  ok('clause 1 of GG-D087 keeps "clause (3) of GG-D083" inside it and holds no fragment', d087[0].clause.includes('supersedes clause (3) of GG-D083 and clause (3) of GG-D085.') && d087[0].clause.startsWith('Song mode shows no CC') && !d087.some((c) => c.clause.startsWith('of GG-D0')));
  ok('clause 3 of GG-D087 is the Chance rule, whole', d087[2].clause.startsWith('Whether a hit counts as an anchor') && d087[2].clause.endsWith('replaced by it.'));
  const d114 = numberedClauses(D114);
  ok('a reference "GG-D109 (2)" inside clause 1 does not start a clause', d114.length === 2 && d114[0].clause.includes('GG-D109 (2) and GG-D110 (2)') && d114[1].n === 2);
  ok('the clauses a replacing line numbers leave the index: replaced [3] drops the Chance rule, not a fragment', (() => {
    const kept = indexClauses([{ id: 'GG-D087', kind: 'decision', title: 'x', text: D087, replaced: [3] }]).clauses.map((c) => c.clause.slice(0, 12));
    return kept.join('|') === 'Song mode sh|The generato|CC goes to t|Hand-drawn C|Stamp turns ';
  })());
  ok('regression: a plain numbered paragraph, a text before clause 1, and an unnumbered paragraph cut as before',
    decisionClauses('**Decision:** (1) First rule here. (2) Second rule; with more.\n\n**Why:** because').join('|') === 'First rule here.|Second rule; with more.'
    && decisionClauses('**Decision:** All as recorded. (1) One. (2) Two.').join('|') === 'All as recorded.|One.|Two.'
    && decisionClauses('**Decision:** One thing. Two things.').join('|') === 'One thing.|Two things.'
    && decisionClauses('no paragraph').length === 0);
  ok('clauses run together with a comma or a line break still split: "(1) a, (2) b" and a numbered list on lines',
    decisionClauses('**Decision:** (1) Alpha rule, (2) Beta rule.').join('|') === 'Alpha rule,|Beta rule.'
    && decisionClauses('**Decision:**\n(1) Alpha rule\n(2) Beta rule\n\n**Why:** x').join('|') === 'Alpha rule|Beta rule');
} finally {
  done();
}

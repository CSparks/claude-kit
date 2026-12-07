// question-clause precision (KIT-T1227): the clause matcher weights each stem by rarity over the store's decision clauses and
// blocks only a clause that shares a rare stem and enough weight. Unrelated decisions that share common stems with a
// questionnaire pass; a true restatement (GG-D080 clause 2, GG-D068) blocks and the block names the rare stems.
// Run: node hooks/question-clause-precision.test.mjs

import { spawnSync } from 'node:child_process';
import { writeFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { ENV, ROOT, adopted, cleanup, hook, reporter } from './test-harness.mjs';
import { clauseMatches, clauseMisses, indexClauses, nearestDecisions } from './lib/question-clause-grounding.mjs';
import { GROUNDED_CLAUSE_SCORE, NEAREST_PER_QUESTION, NEAREST_TITLES_PER_QUESTION } from './lib/question-checks.mjs';
import { storeDocs } from './lib/store-docs.mjs';
import { supersededIds } from './lib/superseded-decisions.mjs';
import { SONGS_QUESTIONNAIRE, SONGS_RULED_IDS, writeSongsStore } from './question-songs-fixture.mjs';

const { ok, done } = reporter('question-clause-precision');
const GATE = 'question-grounded-gate.mjs';
const FILLERS = 40;
const COMMON_STEMS = 6;

const decision = (id, title, ...clauses) => ({ id, kind: 'decision', title, text: `**Decision:** ${clauses.map((c, i) => `(${i + 1}) ${c}`).join(' ')}\n\n**Why:** none` });
const filler = (n) => decision(`GG-D${900 + n}`, `Filler ${n}`, 'The Song scene track setting of each project group pads role follows the plan.');

const D080 = decision('GG-D080', 'Song mode generation layers: Song settings drive Scene settings',
  'Three layers, strictly ordered.',
  "Event data is a pure function of its scene's settings plus the scene seed; a scene render reads no Song setting (the plan and render split already ruled).",
  'The Song-to-Scene step is the plan stage.');
const D068 = decision('GG-D068', 'Song-mode scene metadata is inert, stored in the scene',
  'Song level holds only the parameters that drive what gets populated at scene level.',
  'Every generator value and every timeline-varying parameter, presence included, is stored in the scene as metadata. Scene mode and playback ignore it except engine-read attributes such as swing.');
const FALSE_HITS = [
  decision('GG-D032', 'Release model', 'The founder purchase unlocks perks for every project, group licence and song pack.'),
  decision('GG-D073', 'Song mode design rulings', 'Roles derive from tracks: every track has a role; the Roles modal lists each project track.'),
  decision('GG-D104', 'Gauntlet round 1 rulings', 'The bass lag behind the kick is a per scene setting in ticks, drivable from the Song settings.'),
  decision('GG-D106', 'Gauntlet round 2 rulings', 'Old projects keep stored track pitch settings; there is no migration.'),
  decision('GG-D091', 'The song generator chooses sounds from sample folders', 'Sound choice from sample folders is a separate layer; the song generator picks pads for a group.'),
];
const docs = [D080, D068, ...FALSE_HITS, ...Array.from({ length: FILLERS }, (_, n) => filler(n))];

const KIT_QUESTIONS = [
  'Where should a kit live: saved with the project, per Group pads, or in the Song settings of each track?',
  'Should the Group mix of a kit keep one track setting per pads row across the project and the Song?',
  'Which machines become kits: the pads of a Group, or any Song track with a role setting in the project?',
];
const REPLAY_D080 = 'Should a scene render read any Song setting, or only the settings stored in its scene?';
const REPLAY_D068 = 'Should every generator value, presence included, be stored in the scene as metadata that Scene mode and playback ignore?';

try {
  const hitsOf = (text) => clauseMatches(docs, text).map((m) => m.id);
  const falseIds = FALSE_HITS.map((d) => d.id);
  ok('the five unrelated decisions are never matched by a kit questionnaire sharing their common stems',
    KIT_QUESTIONS.every((q) => !hitsOf(q).some((id) => falseIds.includes(id))));
  ok('the common stems are common in the fixture store (the false hits are what the rule must hold back)', (() => {
    const ix = indexClauses(docs);
    return ['song', 'project', 'group', 'sett'].every((s) => !ix.isRare(s));
  })());
  ok('GG-D080 clause 2 restated blocks, with the clause, the rare stems and a score at the threshold or above', (() => {
    const m = clauseMatches(docs, REPLAY_D080).find((x) => x.id === 'GG-D080');
    return m && m.clause.includes('a scene render reads no Song setting') && m.rare.includes('render') && m.rare.includes('read') && m.score >= GROUNDED_CLAUSE_SCORE;
  })());
  ok('GG-D068 restated blocks', hitsOf(REPLAY_D068).includes('GG-D068'));
  ok('a cited restatement passes: clauseMisses names it uncited and drops it cited', clauseMisses(docs, [{ question: REPLAY_D080 }], 'nothing').some((m) => m.id === 'GG-D080')
    && clauseMisses(docs, [{ question: REPLAY_D080 }], 'ruled in GG-D080').every((m) => m.id !== 'GG-D080'));

  const commons = ['song', 'scene', 'track', 'setting', 'project', 'group'];
  ok('negative control: a text of only common stems never matches, however many it shares', commons.length === COMMON_STEMS
    && clauseMatches(docs, 'The song scene track setting project group.').length === 0);

  const d = adopted(false);
  const dir = join(d, '.ai', 'decisions');
  mkdirSync(dir, { recursive: true });
  for (const x of docs) writeFileSync(join(dir, `${x.id}-x.md`), `---\nid: ${x.id}\ntitle: ${x.title}\ndate: 2026-11-14\n---\n${x.text}\n`);
  const ask = (question) => hook(GATE, { tool_name: 'AskUserQuestion', tool_input: { questions: [{ question, header: 'Kit', options: [{ label: '(Recommended) Yes' }, { label: 'No' }] }] } }, d);
  ok('the gate passes every kit questionnaire the five unrelated decisions share stems with', KIT_QUESTIONS.every((q) => ask(q).code === 0));
  const blocked = ask(REPLAY_D080);
  ok('the gate blocks the GG-D080 restatement and the block names the id, the clause, the rare stems and the score',
    blocked.code === 2 && blocked.out.includes('GG-D080 (decision)') && blocked.out.includes('a scene render reads no Song setting') && /matched rare words: [a-z, ]*render/.test(blocked.out) && /score \d/.test(blocked.out));
  ok('the gate passes the same restatement once GG-D080 is cited', ask(`${REPLAY_D080} GG-D080 (generation layers) rules it.`).code === 0);
  const dry = spawnSync(process.execPath, [join(ROOT, 'scripts', 'q.mjs'), 'gates', 'question', '--check-text', REPLAY_D080, '--root', d], { cwd: d, encoding: 'utf8', env: ENV });
  ok('--check-text prints the matched decision with its score, the block threshold and the rare stems', dry.stdout.includes('GG-D080')
    && /score \d/.test(dry.stdout) && dry.stdout.includes(`gate blocks at ${GROUNDED_CLAUSE_SCORE}`) && /rare stems: [a-z, ]*render/.test(dry.stdout));

  const replacing = (value) => `---\nid: XX-D9\ntitle: replacing\nsupersedes: ${value}\n---\n`;
  const replaced = (value) => [...supersededIds([replacing(value)])].sort().join();
  ok('KIT-T1793: a bare id list supersedes the whole decision; an id with a label in brackets is scoped and does not (KIT-T1798)',
    replaced('XX-D1, XX-D2') === 'XX-D1,XX-D2' && replaced('XX-D3 (presence per track)') === '' && replaced('XX-D1 XX-D2') === 'XX-D1,XX-D2');
  ok('KIT-T1793: a field that names a clause, a half or a line of a decision supersedes none of it', [
    'the voice order of the default pad layout in a header (pads 1 to 5), recorded under XX-D4 (7)',
    'XX-D5 clause (3), XX-D6 clause (3), the XX-D7 assistant-added line that XX-D5 (3) overrides XX-D8',
    'XX-D5 (2), XX-D6 (2)', 'XX-D4 (1) (2)', 'the "roles are project level" half of XX-D4 for stored scenes',
  ].every((v) => replaced(v) === ''));
  ok('KIT-T1793: a title phrase supersedes whole unless it scopes the id to a clause', supersededIds(['---\nid: XX-D9\ntitle: newer (supersedes XX-D5 and XX-D6)\n---\n']).size === 2
    && supersededIds(['---\nid: XX-D9\ntitle: newer (supersedes XX-D5 (2))\n---\n']).size === 0);

  const songs = adopted(false);
  writeSongsStore(songs);
  const songDocs = storeDocs(songs);
  ok('KIT-T1793: the ruling a clause-scoped supersedes line names stays in the store', SONGS_RULED_IDS.every((id) => songDocs.some((x) => x.id === id)));
  ok('KIT-T1793: no clause of the store is restated by wording, so nothing blocks (the two rulings are met by meaning only)', clauseMisses(songDocs, SONGS_QUESTIONNAIRE, '').length === 0);
  const [meter, key] = SONGS_QUESTIONNAIRE;
  const closest = (q, cited = '') => nearestDecisions(songDocs, q, cited);
  ok('KIT-T1793: the closest list of the meter and the key question holds both rulings, below the block score, within the cap',
    [meter, key].every((q) => SONGS_RULED_IDS.every((id) => closest(q).some((m) => m.id === id)) && closest(q).filter((m) => m.tier === 'clause').length <= NEAREST_PER_QUESTION
      && closest(q).length <= NEAREST_PER_QUESTION + NEAREST_TITLES_PER_QUESTION && closest(q).every((m) => m.score >= GROUNDED_CLAUSE_SCORE) && clauseMatches(songDocs, q.question).every((m) => !SONGS_RULED_IDS.includes(m.id))));
  ok('KIT-T1793: a ruling the questionnaire already cites is not listed', closest(meter, 'GG-D073 and GG-D079 rule it').every((m) => !SONGS_RULED_IDS.includes(m.id)));
  const songAsk = (qs) => hook(GATE, { tool_name: 'AskUserQuestion', tool_input: { questions: qs } }, songs);
  const advisoryOf = (r) => { try { return JSON.parse(r.out).hookSpecificOutput.additionalContext; } catch { return ''; } };
  const listed = songAsk(SONGS_QUESTIONNAIRE);
  ok('KIT-T1793: the gate lets the questionnaire through and lists both rulings with their clause as context',
    listed.code === 0 && SONGS_RULED_IDS.every((id) => advisoryOf(listed).includes(id)) && /GG-D079[^\n]*(preset|hidden)[^\n]*score \d/.test(advisoryOf(listed)) && /GG-D073[^\n]*meter[^\n]*score \d/.test(advisoryOf(listed))
    && advisoryOf(listed).includes('not a block'));
  ok('KIT-T1793: ranks 1 to 5 of a question carry their clause, ranks 6 to 10 their title only', [meter, key].every((q) => closest(q).every((m, rank) => m.tier === (rank < NEAREST_PER_QUESTION ? 'clause' : 'title')))
    && closest(meter).some((m) => m.tier === 'title'));
  const titleLine = advisoryOf(listed).split('\n').find((l) => l.includes('GG-D077')) || '';
  ok('KIT-T1793: a title-tier ruling prints under its own heading, with no clause quoted', advisoryOf(listed).includes('Also near, title only') && titleLine.includes('(score') && !titleLine.includes('nearest the'));
  ok('KIT-T1793: the list names the ruling once however many questions it is nearest to', (advisoryOf(listed).match(/GG-D073/g) || []).length === 1);
  const citing = songAsk(SONGS_QUESTIONNAIRE.map((q) => ({ ...q, question: `${q.question} GG-D073 and GG-D079 govern it.` })));
  ok('KIT-T1793: the same questionnaire naming both rulings lists neither', citing.code === 0 && SONGS_RULED_IDS.every((id) => !advisoryOf(citing).includes(id)));
  ok('negative control: a questionnaire about other words lists no decision', advisoryOf(songAsk([{ question: 'Which text should the stadium sign carry?', header: 'Sign', options: [{ label: '(Recommended) Welcome' }, { label: 'Goodbye' }] }])) === '');
} finally {
  cleanup();
}

done();

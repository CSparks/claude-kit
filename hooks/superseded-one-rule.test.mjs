// superseded-one-rule (KIT-T1798): one rule says which decision a `supersedes:` line replaces whole, and every reader uses it:
// the questionnaire store (store-docs), orient's standing list and the contract's stale-citation map. A line that scopes an id
// to a clause, half or line leaves the decision in force; the clause numbers it names leave the question matcher's index.
// Run: node hooks/superseded-one-rule.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, reporter, tmpDir } from './test-harness.mjs';
import { supersededIds, wholeSupersededIds, replacedClauses } from './lib/superseded-decisions.mjs';
import { retiredFrom } from '../scripts/contract-rules/superseded-citations.mjs';
import { decisionViews } from './legacy/lib/orient/decisions.mjs';
import { storeDocs } from './lib/store-docs.mjs';
import { indexClauses, clauseMatches } from './lib/question-clause-grounding.mjs';

const { ok, done } = reporter('superseded-one-rule');

// Lines as recorded in real stores, the whole ones and the scoped ones.
const WHOLE = ['GG-D120', 'GG-D120, GG-D121', 'SP-D063 SP-D122', 'KIT-D116 and KIT-D117'];
const SCOPED = [
  'the voice order of the default pad layout in a header (pads 1 to 5), recorded under GG-D073 (7)',
  'GG-D083 clause (3), GG-D085 clause (3), the GG-D086 assistant-added line that GG-D083 (3) overrides GG-D047',
  'GG-D109 (2), GG-D110 (2)', 'GG-D121 (1) (2)', 'GG-D066 (presence per track)',
  'the "roles are project level" half of GG-D068 for stored scenes (already narrowed by GG-D104 clause 3); refines GG-D106 clause 3',
];
const idsOf = (value) => [...supersededIds([`---\nid: XX-D9\ntitle: t\nsupersedes: ${value}\n---\n`])].sort().join();
const retiredOf = (value) => [...retiredFrom([{ id: 'XX-D9', supersedes: value, status: '' }]).keys()].sort().join();

try {
  ok('a bare id, a list and a space-separated list replace each decision whole', WHOLE.every((v) => wholeSupersededIds(v).length >= 1) && wholeSupersededIds('GG-D120, GG-D121').join() === 'GG-D120,GG-D121');
  ok('a line that scopes an id to a clause, a half or a line replaces nothing whole', SCOPED.every((v) => wholeSupersededIds(v).length === 0));
  ok('the store reader and the stale-citation map read every line alike', [...WHOLE, ...SCOPED].every((v) => idsOf(v) === retiredOf(v)));

  const root = tmpDir('kit-one-rule-');
  const dir = join(root, '.ai', 'decisions');
  mkdirSync(dir, { recursive: true });
  const file = (id, supersedes, decision = '(1) First rule here. (2) Second rule here.') => writeFileSync(join(dir, `${id}-x.md`), `---\nid: ${id}\ntitle: Title of ${id}\nstanding: true\nsupersedes: ${supersedes}\n---\n\n**Decision:** ${decision}\n`);
  file('XX-D010', '');
  file('XX-D011', '');
  file('XX-D012', 'XX-D010 clause (2), the XX-D011 line that XX-D010 (2) overrides');
  file('XX-D013', 'XX-D011');
  const standing = decisionViews(root).standingDecisions('', []);
  ok('orient lists a decision a later one replaces only in part, never one replaced whole', standing.shownIds.includes('XX-D010') && !standing.shownIds.includes('XX-D011'));
  ok('the questionnaire store keeps the part-replaced decision and drops the whole-replaced one', (() => {
    const ids = storeDocs(root).map((d) => d.id);
    return ids.includes('XX-D010') && !ids.includes('XX-D011');
  })());

  ok('clause numbers a line names are read: "ID (n)", "ID clause (n)", "ID (1) (2)", "(clause n", "ID#n", and a bare id names none', (() => {
    const found = replacedClauses([
      '---\nid: AA-D2\nsupersedes: AA-D1 (2), AA-D3 clause (3), AA-D4 (1) (2)\n---\n',
      '---\nid: AA-D5\nsupersedes: the pad part of AA-D6 (clause 2, which left them to a lookup); AA-D7\namends: AA-D8#1\n---\n',
      '---\nid: AA-D9\ntitle: newer (supersedes AA-D10 (2) and AA-D11 (3))\nsummary: extends AA-D12 (4)\n---\n',
    ]);
    const nums = (id) => [...(found.get(id) || [])].join();
    return nums('AA-D1') === '2' && nums('AA-D3') === '3' && nums('AA-D4') === '1,2' && nums('AA-D6') === '2' && nums('AA-D7') === '' && nums('AA-D8') === '1'
      && nums('AA-D10') === '2' && nums('AA-D12') === '';
  })());

  const OLD = 'Old rule says the sprocket gasket must always seat flush against the manifold.';
  const KEPT = 'Kept rule says the harbour crane operator reads the tide chart hourly.';
  const withNumber = storeDocsOf('XX-D020', 'XX-D021 (1)');
  const withoutNumber = storeDocsOf('XX-D020', 'the sprocket half of XX-D021');
  const restates = (docs) => clauseMatches(docs, 'The sprocket gasket must always seat flush against the manifold.').some((m) => m.id === 'XX-D021');
  ok('a replaced clause the replacing line numbers is left out of the index; the other clause stays', !restates(withNumber)
    && indexClauses(withNumber).clauses.filter((c) => c.id === 'XX-D021').length === 1 && indexClauses(withNumber).clauses.find((c) => c.id === 'XX-D021').clause.startsWith('Kept rule'));
  ok('a line that names no number leaves every clause of the decision indexed (the replaced text can still match)', restates(withoutNumber)
    && indexClauses(withoutNumber).clauses.filter((c) => c.id === 'XX-D021').length === 2);

  function storeDocsOf(replacerId, supersedes) {
    const r = tmpDir('kit-one-rule-idx-');
    const d = join(r, '.ai', 'decisions');
    mkdirSync(d, { recursive: true });
    writeFileSync(join(d, 'XX-D021-x.md'), `---\nid: XX-D021\ntitle: Old\n---\n\n**Decision:** (1) ${OLD} (2) ${KEPT}\n`);
    writeFileSync(join(d, `${replacerId}-x.md`), `---\nid: ${replacerId}\ntitle: New\nsupersedes: ${supersedes}\n---\n\n**Decision:** (1) Something unrelated entirely about gulls.\n`);
    return storeDocs(r);
  }
} finally {
  cleanup();
}

done();

// contract-rules.test.mjs — the process-failure preventions the base contract and the dispatching commands
// must carry (KIT-D156): flush the anchor at every commit/landing/decision, the dispatch checklist, and store reads
// through q show. Run: node scripts/contract-rules.test.mjs

import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { KIT_ROOT } from './dispatch-ladder.mjs';
import { adopted, cleanup, hook, reporter } from '../hooks/test-harness.mjs';
import { retiredDecisions, staleCitations } from './contract-rules/superseded-citations.mjs';
import { testRunOrders } from '../hooks/dispatch-tests.mjs';

const { ok, done } = reporter('contract-rules');
// KIT-D165 moves a model alias and names KIT-D080 as superseded; the rule KIT-D080 sets (no model: line) stands (KIT-D088 retires only its rows).
const CONTRACT_CITATION_EXEMPT = { 'KIT-D080': 'KIT-D165 refreshes the aliases; the no-model-line rule stands' };
const read = (rel) => readFileSync(join(KIT_ROOT, rel), 'utf8');

try {
  const base = read('docs/rules/contract.md');
  const startup = read('user-config/CLAUDE.global.md');
  const named = [...startup.matchAll(/"([^"\n<]{5,40})"/g)].map((m) => m[1]);
  ok(`the startup tier stays short (${startup.length} chars) and every section it names is in the full contract (KIT-T2740)`,
    startup.length <= 2800 && startup.includes('<kit>/docs/rules/contract.md') && named.length > 8 && named.every((h) => base.includes(h)),
    named.filter((h) => !base.includes(h)).join(', '));
  ok('the base contract says to flush the anchor at every commit, landing receipt and decision, before replying',
    /Flush the anchor \(`t session "<state \+ next steps>"`\) at every commit, landing receipt and decision, the same turn, before replying/.test(base));
  ok('the base contract carries the dispatch checklist with every tag form',
    ['Dispatch checklist', '`q gates agent`', '[<Family N.M>] <label>', '[job: <id>]', '[read-only: <why>]', '[tree: <its root>]', '[maintainer-words:', '[reuses:']
      .every((s) => base.includes(s)));
  ok('the base contract reads store items with q show or Read, never a text tool', /Read a work-store item with `q show <id>` or the Read tool on ONE file; never sed\/cat\/grep\/head on `\.ai\/`/.test(base));
  for (const f of ['commands/work.md', 'commands/drain.md']) {
    const text = read(f);
    ok(`${f} puts the dispatch checklist in the orchestrator's hands`, /Dispatch checklist, every Agent call/.test(text) && text.includes('[job: <id>]') && text.includes('[read-only: <why>]'));
  }
  ok('the base contract says a cap note is never the home of a ruling and names the promotion, the Stop block and the clear (KIT-T938)',
    ['A `cap` note is never the home of a ruling', 'RULING CAPTURED', 't decide --file <draft.md> --from <inbox id>', 'Stop hook blocks once', 't triage <id> --skip', 'orient lists']
      .every((s) => base.includes(s)));
  ok('the base contract puts [rulings-checked: ...] in the dispatch checklist for design and plan briefs', /design or plan brief[\s\S]{0,200}\[rulings-checked: <q inbox or q fts run, or inbox ids read>\|none apply: <why>\]/.test(base));
  for (const f of ['commands/work.md', 'commands/drain.md']) ok(`${f} carries the rulings-checked tag`, read(f).includes('[rulings-checked: <q inbox or q fts run, or inbox ids read>|none apply: <why>]'));
  for (const f of ['commands/work.md', 'commands/drain.md']) ok(`${f} carries the [tests:] tags and no longer orders a test-suite run (KIT-T1186)`,
    read(f).includes('[tests: periodic batch]') && !/run the\s+test suite/.test(read(f)));
  for (const f of ['commands/work.md', 'commands/drain.md', 'agents/patch-worker.md']) ok(`${f} orders no test run by the gate's own matcher`, testRunOrders(read(f)).length === 0);
  for (const f of ['commands/work.md', 'commands/drain.md']) ok(`${f} carries the escalate tag for a job dearer than the ticket type's default (KIT-T940)`, /\[escalate: <reason>\]/.test(read(f)));
  ok('the base contract carries the escalate tag in the dispatch checklist (KIT-T940)', /Dispatch checklist[\s\S]{0,1600}\[escalate: <reason>\]/.test(base));
  for (const f of ['agents/analyst.md', 'agents/analyst-max.md']) ok(`${f} names the escalate tag for the dispatcher (KIT-T940)`, /\[escalate: <reason>\]/.test(read(f)));
  ok('the owning commands carry the promotion protocol', read('commands/cap.md').includes('RULING CAPTURED') && read('commands/decide.md').includes('--from <inbox id>') && read('commands/triage.md').includes('t decide --file <draft.md> --from <cap id>'));
  const MESSAGE_FILE_NAME = 'commit-<ticket id>-<six random characters>.txt';
  const RG_AGENTS = ['rg-implementer', 'rg-roads', 'rg-terrain-mesh', 'rg-townplan', 'rg-claims'];
  const delegation = read('docs/delegation.md');
  ok('the base contract names the unique commit message file and the delegation doc tells agents to write it in the shared scratchpad (KIT-T1135)', base.includes(MESSAGE_FILE_NAME) && base.includes('docs/delegation.md') && /agents of one session share one\s+scratchpad/.test(delegation));
  for (const f of ['agents/README.md', 'agents/implementer.md', 'agents/perf-tuner.md', 'agents/rg-ui-engineer.md', ...RG_AGENTS.map((a) => `agents/${a}.md`)]) {
    ok(`${f} names the unique commit message file (KIT-T1135)`, read(f).includes(MESSAGE_FILE_NAME));
  }
  ok('the base contract names the prose-ask gate and his rule that a need from him is a questionnaire (KIT-D168)',
    /Anything you need from him is a questionnaire \(KIT-D168/.test(base) && base.includes('`prose-ask`') && base.includes('or it\'s a process failure'));
  ok('the base contract bans prose "waiting on you" wording without a questionnaire and cites GG-D088 (KIT-T1151)',
    /KIT-T1151; GG-D088\)/.test(base) && base.includes('"waiting on you", "your call"') && base.includes('without a questionnaire the same turn'));
  ok('the base contract makes a dispatch the third step of a process failure and names its gate (KIT-D168)',
    /\(3\) DISPATCH an agent the same\s+turn[\s\S]{0,400}`process-failure-dispatch`/.test(base));
  ok('the base contract hands a large agent\'s work to a fresh one (KIT-D254), names the waste share and tells briefs to redirect long output to a file (KIT-D158)',
    /A large agent hands its work to a fresh one \(KIT-D254\)/.test(delegation) && /From the no-new-work size/.test(delegation) && /At the wind-down size/.test(delegation) && /A large agent hands over \(KIT-D254\)/.test(base)
    && /waste share per agent/.test(delegation) && /redirect long output to a file and read only what they need/.test(delegation) && !/context_ceiling_tokens|no context size limit|at any size/i.test(base + delegation));

  ok('the base contract carries the one tests rule in the maintainer\'s words (touched code tested before its commit, no full suite at commit or push) and names the [tests:] tags (RDG-D065, KIT-D195, KIT-T1186)',
    ['One tests rule (RDG-D065; KIT-D195)', 'TARGETED TESTS are allowed. RUNNING THE WHOLE FUCKING SUITE WITHOUT MY', 'anything that was touched gets tested before commits', 'never runs at a commit or a push', '[tests: troubleshoot <the fault>]', '[tests: periodic batch]', '[tests: none]', 'tests-not-implicit', '[tests-signoff: <his quoted words or the questionnaire answer>]', 'RDG-D065, KIT-T1353']
      .every((s) => base.includes(s)) && !base.includes('RDG-D063') && !base.includes('nothing runs implicitly'));
  const waitRule = read('docs/wait-rule.md');
  ok('the wait rule says touched code is tested before its commit and a whole suite needs his approval in a Cargo workspace, and every agent carries it', /In a Cargo workspace what a change touched is tested before its commit \(KIT-D195\)/.test(waitRule) && waitRule.includes('[tests: periodic batch]') && !waitRule.includes('RDG-D063')
    && ['implementer', 'perf-tuner', 'refactorer', 'game-asset-artist', 'light-and-shadow', 'rg-ui-engineer', 'test-author', ...RG_AGENTS].every((a) => read(`agents/${a}.md`).includes(waitRule)));

  for (const a of ['implementer', 'perf-tuner', 'refactorer', 'game-asset-artist', 'light-and-shadow', 'rg-ui-engineer', 'test-author', 'audio-synthesist', 'editor-workbench', ...RG_AGENTS]) {
    const text = read(`agents/${a}.md`);
    ok(`agents/${a}.md carries the shell delete rule: named files, never a directory or rm -r, git rm for tracked (KIT-T1213)`,
      text.includes('## Shell deletes (KIT-T1213)') && text.includes('one named file per operand: never a directory, `rm -r` or a glob') && text.includes('`git rm -- <path>`'));
  }

  for (const a of ['implementer', 'rg-implementer', 'test-author']) {
    ok(`agents/${a}.md says a throwaway probe lives in its own temporary test file and is removed before the commit (KIT-T1810)`,
      /A throwaway probe[^\n]*lives in its own temporary test file[^\n]*removed before the commit/.test(read(`agents/${a}.md`)));
  }

  for (const a of ['implementer', 'rg-implementer']) {
    const text = read(`agents/${a}.md`);
    ok(`agents/${a}.md says a batched call holds only commands whose output is used, and the compiler counts a list of names (KIT-T1812)`,
      text.includes('A batched call holds only commands whose output is used') && text.includes('the compiler counts a list of names'));
  }

  const store = mkdtempSync(join(tmpdir(), 'contract-rules-'));
  try {
    mkdirSync(join(store, '.ai', 'decisions'), { recursive: true });
    const decide = (id, fm) => writeFileSync(join(store, '.ai', 'decisions', `KIT-${id}-x.md`), `---\nid: KIT-${id}\n${fm}\n---\nbody\n`);
    decide('D116', 'title: ceiling');
    decide('D158', 'supersedes: KIT-D116');
    decide('D061', 'title: rows');
    decide('D088', 'supersedes: KIT-D061 (the ui row)');
    decide('D090', 'title: aliases');
    decide('D166', 'status: rejected\nsupersedes: KIT-D090');
    decide('D130', 'title: ask first');
    decide('D132', 'supersedes: KIT-D130');
    const retired = retiredDecisions(store);
    ok('the store read retires only an unscoped supersede by a live decision', retired.has('KIT-D116') && retired.get('KIT-D116').join() === 'KIT-D158'
      && !retired.has('KIT-D061') && !retired.has('KIT-D090'));
    const planted = '- **Warm reuse has a context ceiling (KIT-D116, amends KIT-D077/D094).** An agent past it is retired.\n';
    const hits = staleCitations(planted, retired);
    ok('negative control: the old ceiling bullet cites a retired decision as its authority and is found', hits.length === 1 && hits[0].id === 'KIT-D116' && hits[0].by.join() === 'KIT-D158' && hits[0].line === 1);
    ok('a "supersedes <id>" clause records the replacement and is not a stale citation', staleCitations('- **Bill of work (KIT-D132, supersedes KIT-D130).**', retired).length === 0);
    ok('a scoped or rejected supersede leaves the citation standing', staleCitations('rows (KIT-D061) and aliases (KIT-D090)', retired).length === 0);
    ok('an exemption with a stated reason keeps its citation', staleCitations(planted, retired, { 'KIT-D116': 'reason' }).length === 0);
  } finally { rmSync(store, { recursive: true, force: true }); }

  const stale = staleCitations(base, retiredDecisions(KIT_ROOT), CONTRACT_CITATION_EXEMPT);
  ok(`the base contract cites no decision a later decision supersedes${stale.map((s) => `; ${s.id} (line ${s.line}) is superseded by ${s.by.join(', ')}`).join('')}`, stale.length === 0);

  const gates = read('hooks/lib/gate-tokens.mjs');
  ok('the tree and read-only token meanings say a scratchpad path is read-only work, not a [tree:]', /a non-git path such as the scratchpad is ignored: use \[read-only:\]/.test(gates));

  const repo = adopted(true);
  writeFileSync(join(repo, '.ai', 'SESSION.md'), '# S\nstate\n');
  const orient = hook('orient.mjs', { hook_event_name: 'SessionStart' }, repo);
  ok('orient tells the session to flush SESSION.md at every commit, landing and decision', /flush: t session at every commit, landing, decision/.test(orient.out));
} finally { cleanup(); }
done();

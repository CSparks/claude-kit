// orient's `!! dispatch:` proposals line reads the kit store's dispatch ledger, never the checkout the hook runs from
// (KIT-T2048): a fixture with no kit store shows no proposals from this machine's live ledger, and a kit store set
// with CLAUDE_KIT_BUG_STORE (the registry's claude-kit project in a real session) still shows its proposals.
// Run: node hooks/orient-dispatch-ledger.test.mjs

import { join } from 'node:path';
import { writeFileSync } from 'node:fs';
import { RULES_APART_ENV } from '../lib/rule-block.mjs';
import { MIN_LANDINGS } from '../../scripts/dispatch-report.mjs';
import { adopted, cleanup, fixtureKit, hook, reporter, tmpDir } from '../test-harness.mjs';

const { ok, done } = reporter('orient-dispatch-ledger');
const EVIDENCE = '2026-01-01';
const LANDED = '2026-02-01T00:00:00Z';

try {
  const project = adopted(false);
  const kit = fixtureKit(EVIDENCE);
  const landing = { ts: LANDED, job: 'design', model: 'sonnet', outcome: 'landed', tokens: 1 };
  writeFileSync(join(kit, '.ai', 'dispatch-outcomes.jsonl'), `${Array.from({ length: MIN_LANDINGS }, () => JSON.stringify(landing)).join('\n')}\n`);
  const base = { [RULES_APART_ENV]: '1', CLAUDE_KIT_LADDER_ROOT: kit, CLAUDE_KIT_DATA_SYNC_HOME: tmpDir('orient-ledger-sync-') };

  const withStore = hook('orient.mjs', {}, project, { ...base, CLAUDE_KIT_BUG_STORE: kit }).out;
  ok('orient KIT-T2048: the kit store\'s ledger gives the proposals line', /!! dispatch: 1 open proposal\(s\) — design: opus->sonnet/.test(withStore));

  const noStore = hook('orient.mjs', {}, project, { [RULES_APART_ENV]: '1', CLAUDE_KIT_BUG_STORE: join(tmpDir('orient-ledger-none-'), 'none') }).out;
  ok('orient KIT-T2048: with no kit store and no project ledger there is no proposals line', !noStore.includes('!! dispatch:'));
} finally {
  cleanup();
}

done();

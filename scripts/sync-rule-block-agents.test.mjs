// sync-rule-block-agents (KIT-T2001): the script rewrites the replacement table and the standing-rules block of each agent definition
// from their sources, leaves the front matter and the rest of the body alone, and is idempotent. Run: node scripts/sync-rule-block-agents.test.mjs

import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { replacementTableText } from '../hooks/lib/agent-gate-guide.mjs';
import { standingRulesText, RULE_BLOCK_TITLE } from '../hooks/lib/rule-block.mjs';
import { BLOCK_HEAD, syncAgents, syncedText } from './sync-rule-block-agents.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};

const FRONT = '---\nname: sample\ndescription: A sample agent.\ntools: Read\n---\n\n';
const TAIL = 'You are a sample.\n\n## Hard limits\n- Never edit.\n';
const CURRENT = `${FRONT}${replacementTableText()}\n\n${standingRulesText()}\n\n${TAIL}`;
const STALE_RULE = standingRulesText().replace(/^- Search with.*$/m, '- Search with the old first rule.');
const STALE_TABLE = replacementTableText().replace(/^- A pattern in ONE named file.*$/m, '- An old table line.');

const dir = mkdtempSync(join(tmpdir(), 'sync-rule-block-'));
try {
  writeFileSync(join(dir, 'current.md'), CURRENT);
  writeFileSync(join(dir, 'stale-rule.md'), `${FRONT}${replacementTableText()}\n\n${STALE_RULE}\n\n${TAIL}`);
  writeFileSync(join(dir, 'stale-table.md'), `${FRONT}${STALE_TABLE}\n\n${standingRulesText()}\n\n${TAIL}`);
  writeFileSync(join(dir, 'no-table.md'), `${FRONT}${standingRulesText()}\n\n${TAIL}`);
  writeFileSync(join(dir, 'no-block.md'), `${FRONT}${TAIL}`);
  writeFileSync(join(dir, 'README.md'), 'readme\n');

  const dry = syncAgents(dir, { write: false });
  check('a dry run lists the stale files and writes nothing', dry.join() === 'no-table.md,stale-rule.md,stale-table.md' && readFileSync(join(dir, 'stale-rule.md'), 'utf8').includes('old first rule'));

  const changed = syncAgents(dir);
  check('a run rewrites exactly the stale files', changed.join() === 'no-table.md,stale-rule.md,stale-table.md');
  for (const name of ['current.md', 'stale-rule.md', 'stale-table.md', 'no-table.md']) {
    check(`${name} ends carrying the current table and block, front matter and tail intact`, readFileSync(join(dir, name), 'utf8') === CURRENT);
  }
  check('a file with no standing-rules block is left alone', readFileSync(join(dir, 'no-block.md'), 'utf8') === `${FRONT}${TAIL}` && syncedText(`${FRONT}${TAIL}`) === null);
  check('a block under a title whose note differs is found and replaced', syncedText(CURRENT.replace(RULE_BLOCK_TITLE, `${BLOCK_HEAD}an older note) ===`)) === CURRENT);
  check('a table under a title whose note differs is replaced, not doubled', syncedText(CURRENT.replace(' ===\n- A pattern', ' (an older note) ===\n- A pattern')) === CURRENT);
  check('README.md is never touched', readFileSync(join(dir, 'README.md'), 'utf8') === 'readme\n');
  check('a second run is idempotent and changes nothing', syncAgents(dir).length === 0 && readFileSync(join(dir, 'stale-rule.md'), 'utf8') === CURRENT);
  check('the block title stands once per file', readFileSync(join(dir, 'stale-table.md'), 'utf8').split(RULE_BLOCK_TITLE).length === 2);

  const script = fileURLToPath(new URL('./sync-rule-block-agents.mjs', import.meta.url));
  const live = spawnSync(process.execPath, ['--no-warnings', script, '--check'], { encoding: 'utf8' });
  check('the command line --check prints a count and exits 0 or 1 only', /^stale: \d+ agent definition/.test(live.stdout) && [0, 1].includes(live.status));
} finally {
  rmSync(dir, { recursive: true, force: true });
}

console.log(`\nsync-rule-block-agents: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

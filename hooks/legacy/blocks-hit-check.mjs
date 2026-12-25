#!/usr/bin/env node
// SubagentStop — holds a subagent once whose run hit a kit hook block and whose report carries no `Blocks hit:` line
// (KIT-T1884): a read-only agent cannot ticket its own block, so the report is how the coordinator learns of it. The agent
// is told which blocks its transcript shows and to deliver its report again with the line. Any report the agent gave (every
// hand-back attempt, even one refused as a duplicate, and its last text) may carry the line (KIT-T1921). A stop that ends a
// turn only to wait for the agent's own background shell, before any hand-back, is no report and is not held (KIT-T2014). Runs as a rider (lib/riders.mjs)
// after agent-roster.mjs. `stop_hook_active` allows (one hold per stop), and so does any error. A report that calls a block
// "gate too strict" records that verdict for its check (lib/gate-strictness.mjs, KIT-D190).

import { excludeFooter, gitRoot, pathExcluded, payload } from '../lib.mjs';
import { BLOCKS_HIT_RULE, agentReport, agentReports, kitBlocks, namesBlocks, strictChecks, waitingTurn } from './lib/blocks-hit.mjs';
import { recordVerdict } from '../lib/gate-strictness.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const CHECK_ID = 'blocks-hit';

try {
  const p = await payload();
  const file = p.agent_transcript_path || p.agentTranscriptPath;
  if (p.stop_hook_active || !file) process.exit(0);
  const root = gitRoot(p.cwd || undefined);
  if (root && pathExcluded(root, CHECK_ID, '.')) process.exit(0);
  const blocks = kitBlocks(file);
  const report = agentReports(file).find(namesBlocks) ?? agentReport(file);
  if (blocks.length && namesBlocks(report)) {
    const note = `agent report: ${(report.split('\n').find((l) => /too strict/i.test(l)) || '').trim()}`;
    for (const check of strictChecks(report, blocks.map((b) => b.check))) recordVerdict({ check, stopped: true, note, session: p.session_id });
  }
  if (!blocks.length || namesBlocks(report) || waitingTurn(file)) process.exit(0);
  process.stderr.write([
    '',
    `Your run hit ${blocks.length} kit hook block(s) and your report has no \`Blocks hit:\` line (KIT-T1884):`,
    ...blocks.map((b) => `  - ${b.check}: ${b.line}`),
    BLOCKS_HIT_RULE,
    'Deliver your full report again with that line added.',
    '',
    excludeFooter(CHECK_ID),
  ].join('\n'));
  process.exit(2);
} catch (e) {
  checkFault('blocks-hit-check', CHECK_ID, e);
}
process.exit(0);

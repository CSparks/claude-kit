#!/usr/bin/env node
// SubagentStart — hand every subagent of an adopted repo the standing rules block (lib/rule-block.mjs, KIT-T1463) and the
// shell forms two gates refuse and the tool to call instead (agent-gate-guide.mjs, KIT-T1439). The context rides the start event, so it reaches a `general-purpose` writer that has no
// kit agent definition and a brief that never mentioned it. Not a gate: always exit 0, fail-open, prints nothing in an
// unadopted repo.

import { payload, gitRoot, adopted } from './lib.mjs';
import { GATE_GUIDE, buildsRunLine } from './lib/agent-gate-guide.mjs';
import { writerId } from './lib/tool-writes.mjs';
import { subagentId } from './lib/subagent-id.mjs';
import { ruleBlockLines } from './lib/rule-block.mjs';
import { BLOCKS_HIT_RULE } from './lib/blocks-hit.mjs';
import { checkFault } from './lib/check-fault.mjs';

try {
  const p = await payload();
  const root = gitRoot(p && p.cwd ? p.cwd : undefined);
  if (adopted(root)) {
    process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: 'SubagentStart', additionalContext: [...ruleBlockLines(), BLOCKS_HIT_RULE, ...[buildsRunLine(writerId(p.session_id, subagentId(p)))].filter(Boolean), ...GATE_GUIDE].join('\n') } }));
  }
} catch (e) {
  checkFault('subagent-gate-guide', 'gate-guide', e);
}
process.exit(0);

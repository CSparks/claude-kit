#!/usr/bin/env node
// PreToolUse (Write|Edit|Bash|PowerShell) — an agent never writes the machine registry, ~/.claude/claude-kit-projects.json
// (KIT-T2080). It names the backup roots land-patch trusts, the kit data root and the excluded trees; only the maintainer
// changes it, outside an agent session. Blocks a Write or Edit of that file and a shell command that writes it (hooks/lib/registry-write.mjs).
// A read passes. No exclusion: there is no reason for an agent to write this file.
// exit 2 = block, 0 = allow. Fails open on any error.

import { payload } from '../lib.mjs';
import { triageFooter } from '../lib/block-triage.mjs';
import { registryShellWrites, registryToolWrite } from './lib/registry-write.mjs';
import { AMBIGUOUS_MESSAGE, describeAmbiguity, shellOfTool } from '../lib/shell-segments.mjs';
import { checkFault } from '../lib/check-fault.mjs';

try {
  const p = await payload();
  const input = p.tool_input || {};
  const shell = shellOfTool(p.tool_name);
  const found = registryToolWrite(p.tool_name, input) || registryShellWrites(input.command, { shell })[0];
  if (found) {
    process.stderr.write(`
BLOCKED: ${found.ambiguous ? `a shell command may write the machine registry. ${AMBIGUOUS_MESSAGE}\n  ${describeAmbiguity(found.ambiguity)}` : `this call writes the machine registry (${found.path}).`}
  The registry names the kit-owned backup roots land-patch trusts, the kit data root and the excluded trees: an agent never changes it.
  Reading it is fine (the Read tool). A change it needs is the maintainer's, made outside the session: say what is needed and stop.
${triageFooter()}`);
    process.exit(2);
  }
} catch (e) {
  checkFault('registry-guard', 'registry-write', e);
}
process.exit(0);

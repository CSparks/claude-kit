#!/usr/bin/env node
// SessionStart, every source (startup, resume, clear, compact) — prints the standing-rules block (lib/rule-block.mjs) whole,
// as a message of its own, so the orientation and the rules each fit the harness's per-message limit (KIT-D201). The
// orientation and the compaction digest leave the block out when the registration passes them --rules-apart.
// When the block cannot be loaded the message says so in place of the rules: never silent. Always exit 0.

const NOT_PRINTED = '!! STANDING RULES NOT PRINTED (KIT-D201): the rules block could not be loaded';

try {
  const { ruleBlockText } = await import('../lib/rule-block.mjs');
  console.log(ruleBlockText());
} catch (error) {
  console.log(`${NOT_PRINTED} (${error.message}). Read hooks/lib/rule-block.mjs in the claude-kit runtime and tell the maintainer.`);
}
process.exit(0);

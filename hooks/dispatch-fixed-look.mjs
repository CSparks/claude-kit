// fixed-look — a dispatch check for dispatch-guard (KIT-D237). A project lists the files that draw a part whose look a
// decision fixes; a writer's brief whose [paths:] touch one of them names that decision.
//
//   .ai/config.yml:  fixed_looks:
//                      - MAR-D063: crates/game/src/world/ground.rs, crates/game/src/world/roads
//   fixedLookBlock({ root, input, prompt, footer }) -> block message | null (check `fixed-look`)
//
// Only declared paths are compared, never the brief's words: silent for a project that lists none, a read-only brief, and
// a brief whose files are not declared or unknown.

import { declaredPaths } from './dispatch-broker.mjs';
import { readOnlyDispatch } from './dispatch-readonly.mjs';
import { dispatchTargetRoot } from './dispatch-target.mjs';
import { fixedLooks } from './lib/config.mjs';
import { sameFiles } from './lib/path-overlap.mjs';

export const FIXED_LOOK_CHECK = 'fixed-look';

const agentOf = (input) => String(input.subagent_type || input.agent_type || input.task_name || '').trim() || '(default)';
const names = (brief, id) => new RegExp(`\\b${id}\\b`).test(brief);

export function fixedLookBlock({ root, input, prompt, footer }) {
  const brief = String(prompt || '');
  const tree = dispatchTargetRoot(root, input);
  const paths = declaredPaths(brief, tree);
  if (!paths) return null;
  const missed = fixedLooks(tree).filter((look) => sameFiles(paths, look.paths) && !names(brief, look.id));
  if (!missed.length || readOnlyDispatch(root, agentOf(input), brief)) return null;
  return [
    'BLOCKED: this brief changes files whose look a decision fixes, and it does not name that decision (KIT-D237).',
    `  agent: ${agentOf(input)}   tree: ${tree}`,
    ...missed.map((look) => `  ${look.id} fixes the look of: ${look.paths.join(', ')}`),
    '',
    'Read each (q show <id>), then say in the brief what the fixed look is, with the id, and that the agent keeps it.',
    'Work that seems to need another look stops there: the question goes to the maintainer before anything is built.',
    '',
    footer,
  ].join('\n');
}

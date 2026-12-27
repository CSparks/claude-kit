// agent-skeleton — the paste-ready lines a refused dispatch brief needs, printed by `q gates agent --draft` (KIT-T1875): per
// failing check, the tag forms that clear it, read from TOKENS (lib/gate-tokens.mjs) so the printout and the gates cannot
// drift; per warning, the sentence it asks the brief to carry. A check with no tag (an overlap, a stale table) is named with
// the fix its own message gives, never a guessed tag.
//
//   checkIdsOf(text)                         -> the check ids a gate message names in its exclusion footers, in order
//   skeletonLines({ texts, difficultyTag })  -> [string] the SKELETON section, [] when nothing is missing
//       `texts` are the block and note texts of the dry run; `difficultyTag` replaces the generic difficulty form when known

import { TOKENS } from './gate-tokens.mjs';
import { SHARED_TREE_CHECK } from './gate-protocol.mjs';
import { JOB_CHECK } from '../dispatch-job.mjs';
import { DIFFICULTY_CHECK } from '../dispatch-difficulty.mjs';
import { ESCALATION_CHECK } from '../dispatch-escalation.mjs';
import { WORKER_CHECK } from '../dispatch-worker.mjs';
import { HOLDER_CHECK } from '../dispatch-holder.mjs';
import { TREE_PROJECT_CHECK } from '../dispatch-tree-project.mjs';
import { LESSONS_CHECK } from '../dispatch-lessons.mjs';
import { CONFORMANCE_CHECK } from '../dispatch-conformance.mjs';
import { UI_CHECK } from '../dispatch-ui.mjs';
import { SEEDS_CHECK, MIN_SEEDS } from '../dispatch-seeds.mjs';
import { TESTS_CHECK } from '../dispatch-tests.mjs';
import { BRIEF_CHECK } from '../dispatch-brief.mjs';
import { FIXED_LOOK_CHECK } from '../dispatch-fixed-look.mjs';
import { PRIOR_WORK_CHECK } from '../dispatch-prior-work.mjs';
import { RULINGS_CHECK } from '../dispatch-rulings.mjs';
import { FRAMEWORK_CHECK } from '../dispatch-framework.mjs';
import { HANDOFF_CHECK } from '../dispatch-context.mjs';
import { COMPILE_STATE_CHECK } from '../dispatch-compile-state.mjs';
import { UNATTENDED_CHECK } from '../dispatch-unattended.mjs';

const FOOTER_ID = /To exclude from this check \(id: ([\w-]+)\)/g;

const tags = (...keys) => keys.map((k) => TOKENS[k].form);

const CHECK_LINES = {
  [JOB_CHECK]: () => tags('job'),
  [ESCALATION_CHECK]: () => tags('escalate'),
  [SHARED_TREE_CHECK]: () => [...tags('paths'), `or ${TOKENS.readOnly.form} for an agent that writes no repo file, or ${TOKENS.tree.form} for another checkout`],
  [WORKER_CHECK]: () => tags('paths'),
  [HOLDER_CHECK]: () => [`${TOKENS.paths.form} that avoid the files the message names`],
  [TREE_PROJECT_CHECK]: () => ['cite a ticket of that project', `or ${TOKENS.maintainerTree.form}`],
  [LESSONS_CHECK]: () => tags('lessonsChecked'),
  [CONFORMANCE_CHECK]: () => ['name the framework conformance test', `or ${TOKENS.conformanceNotAffected.form}`],
  [UI_CHECK]: () => tags('uiFrameworkChecked'),
  [SEEDS_CHECK]: () => [`name at least ${MIN_SEEDS} seeds or their spread, e.g. "critique on seeds 0-11"`, `or ${TOKENS.notProcedural.form}`],
  [TESTS_CHECK]: () => [`${TOKENS.testsNone.form} naming cargo check`, `or ${TOKENS.tests.form}`, `or, in a repo that uses rapid-game, ${TOKENS.testsSignoff.form}`],
  [BRIEF_CHECK]: () => tags('maintainerWords', 'reuses'),
  [PRIOR_WORK_CHECK]: () => tags('priorWorkChecked'),
  [RULINGS_CHECK]: () => tags('rulingsChecked'),
  [FRAMEWORK_CHECK]: () => tags('frameworkChecked'),
  [FIXED_LOOK_CHECK]: () => ['name each decision the message lists, what look it fixes, and that the agent keeps it'],
  [HANDOFF_CHECK]: () => ['resume the flagged agent once with [write-handoff] first', `or ${TOKENS.handoffWaived.form}`],
};

// Warnings carry no exclusion footer: each is known by the words its own module prints.
const WARNINGS = [
  { check: COMPILE_STATE_CHECK, seen: /compile state/i, line: 'End the turn with the crates you edited compiling (cargo check them).' },
  { check: UNATTENDED_CHECK, seen: /RG_UNATTENDED/, line: 'Set RG_UNATTENDED=1 on every game run.' },
];

export const checkIdsOf = (text) => [...new Set([...String(text || '').matchAll(FOOTER_ID)].map((m) => m[1]))];

export function skeletonLines({ texts = [], difficultyTag = '' } = {}) {
  const joined = texts.join('\n');
  const rows = [];
  for (const id of checkIdsOf(joined)) {
    if (id === DIFFICULTY_CHECK) rows.push(`  ${id}: ${difficultyTag || TOKENS.difficulty.form}`);
    else if (CHECK_LINES[id]) rows.push(`  ${id}: ${CHECK_LINES[id]().join('  ')}`);
  }
  for (const w of WARNINGS) if (w.seen.test(joined)) rows.push(`  ${w.check}: ${w.line}`);
  if (!rows.length) return [];
  return ['SKELETON: add these to the prompt, one line per failing check (fill each <...>; read what a tag claims before writing it):', ...rows];
}

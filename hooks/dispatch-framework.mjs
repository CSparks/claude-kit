// framework-checked — a check for dispatch-guard and plan-exit-gate (KIT-T1095). In a repo that uses a framework with a
// crate index, a plan and a plan or design brief name the indexed crates they read for each mechanism they propose:
// a need the framework already meets was designed twice because the plan was grounded on the crates the game calls.
//
//   crateIndexedFrameworks(root)                          -> [{ framework, file }] for each framework of the repo with a crate index
//   frameworkFirstBlock({ root, subject, text, footer }) -> block message | null (check `framework-checked`)
//   frameworkBlock({ root, input, prompt, footer })       -> the same for a dispatch: plan and design dispatches, and a build, fix,
//                                                            greenfield, targeted-change or refactor brief (not read-only) whose
//                                                            prose mentions kerb, edge, path, road, surface, ground … (KIT-T1716)
//
// Escape: `[framework-checked: <indexed crates read, per mechanism>]` or `[framework-checked: none apply: <why>]`.
// A brief whose `[tree: <path>]` names another checkout is judged by that checkout's frameworks.

import { frameworksFor } from './lib/frameworks.mjs';
import { crateIndexFile, crateNames, frameworkCitationOk, frameworkFirstMessage, geometryWords } from './lib/framework-first.mjs';
import { isDesignDispatch } from './dispatch-rulings.mjs';
import { dispatchJob } from './dispatch-job.mjs';
import { readOnlyDispatch } from './dispatch-readonly.mjs';
import { declaredTreeRoot } from './dispatch-target.mjs';
import { TOKENS } from './lib/gate-tokens.mjs';

export const FRAMEWORK_CHECK = 'framework-checked';
const TOKEN = TOKENS.frameworkChecked.pattern;
const WRITING_JOBS = new Set(['build', 'fix', 'greenfield', 'targeted-change', 'refactor']);

/** The frameworks `root` uses whose crate index file exists, each as { framework, file }. Empty: no citation is asked. */
export function crateIndexedFrameworks(root) {
  return frameworksFor(root).flatMap((framework) => {
    const file = crateIndexFile(root, framework);
    return file ? [{ framework, file }] : [];
  });
}

export function frameworkFirstBlock({ root, subject, text, footer, matched = [] }) {
  const said = TOKEN.exec(String(text || ''))?.[1]?.trim() || '';
  for (const { framework, file } of crateIndexedFrameworks(root)) {
    if (!frameworkCitationOk(said, crateNames(file))) return frameworkFirstMessage({ subject, framework, names: crateNames(file), said, footer, matched });
  }
  return null;
}

// A job that writes code, briefed with ground, edge or marking words, is judged like a plan brief.
function geometryWork(root, input, prompt) {
  const agent = String(input.subagent_type || input.agent_type || input.task_name || '').trim() || '(default)';
  if (!WRITING_JOBS.has(dispatchJob(root, input)) || readOnlyDispatch(root, agent, prompt)) return [];
  return geometryWords(`${prompt}\n${input.description || ''}`);
}

export function frameworkBlock({ root, input, prompt, footer }) {
  const tree = declaredTreeRoot(input) || root;
  if (isDesignDispatch(root, input, prompt)) return frameworkFirstBlock({ root: tree, subject: 'plan or design brief', text: prompt, footer });
  const matched = geometryWork(root, input, prompt);
  if (!matched.length) return null;
  return frameworkFirstBlock({ root: tree, subject: 'build or fix brief', text: prompt, footer, matched });
}

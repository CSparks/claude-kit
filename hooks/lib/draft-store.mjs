// draft-store — the project store a `q gates` dry run judges, found the way the live question-grounded gate finds it: the git
// root of the directory the gates run in, adopted only when it holds `.ai` (KIT-T1700). The caller decides what none means.
//
//   draftStore(dir) -> { found: false, dir, text }                  no adopted project there: the grounding gates judge nothing
//                   -> { found: true, root, decisions, tickets, text }   the store the matchers read, with its in-force counts
//       text is the one line the dry run prints so the store judged is never a guess

import { gitTry } from './exec.mjs';
import { adopted } from './paths.mjs';
import { storeDocs } from './store-docs.mjs';

const ROOT_FLAG = '--root';

export function draftStore(dir) {
  const top = gitTry(['rev-parse', '--show-toplevel'], dir);
  const root = top.ok ? top.out.trim() : '';
  if (!adopted(root)) {
    return {
      found: false,
      dir,
      text: `no project store at ${dir}: the grounding gates read the decisions and open tickets of the git root they run in and judged nothing. Run this from the project's directory, or add ${ROOT_FLAG} <project dir>.`,
    };
  }
  const docs = storeDocs(root);
  const decisions = docs.filter((d) => d.kind === 'decision').length;
  const tickets = docs.length - decisions;
  return { found: true, root, decisions, tickets, text: `grounding judged against the store of ${root}: ${decisions} decisions in force, ${tickets} open tickets (${ROOT_FLAG} <project dir> judges another project).` };
}

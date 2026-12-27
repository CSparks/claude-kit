// gate-tokens — the one definition of every tag a gate accepts (KIT-T898, KIT-D147). A gate matches `pattern`;
// `q gates <gate>` prints `form` and `meaning`; hooks/gate-tokens.test.mjs proves each form satisfies its pattern, so
// the printout and the gate cannot drift. Tags go in the prompt of the gated call unless a gate says otherwise.
//
//   TOKENS.<key>.{ name, form, meaning, pattern }

import { ID_CITE_SRC } from './ids.mjs';
import { localDate } from '../../scripts/local-date.mjs';
import { REFRESH_PATHS_TAG } from './model-refresh-paths.mjs';

const token = (name, form, meaning, pattern) => ({ name, form, meaning, pattern });

/** The reassessment tag for a date: the date must equal the one in research/models-capability-<date>.md. */
export const modelRefreshForm = (date) => `[model-refresh: ${date}]`;

export const TOKENS = {
  job: token('job', '[job: fix]', 'the capability-table job this delegation serves (prompt or description; kit agents carry no default)', /\[job:\s*([\w-]+)\s*\]/i),
  difficulty: token('difficulty', '[difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m]', 'the assessed difficulty of this job (KIT-T1414): each field 0-2, the sum names the tier and the tier the family (KIT-D169, KIT-D170)', /\[difficulty:\s*[^\]]+\]/i),
  modelOverride: token('model-override', '[model-override: <reason>]', 'run a model outside the job row on purpose; the reason is logged on the roster row', /\[model-override:\s*([^\]\s][^\]]*)\]/i),
  allowFable: token('allow-fable', '[allow-fable: <reason>]', 'keep a deliberate model-less fable inherit', /\[allow-fable\b/i),
  escalate: token('escalate', '[escalate: <reason>]', 'a job dearer than the ticket type default (a failed first pass, spatial work, a regression)', /\[escalate:\s*([^\]\s][^\]]*)\]/i),
  readOnly: token('read-only', '[read-only: <reason>]', 'a writer-capable agent type that writes no repo file: research, or design/artifact work that writes only the scratchpad', /\[read-only:\s*([^\]\s][^\]]*)\]/i),
  tree: token('tree', '[tree: <absolute path>]', 'the git checkout root this agent writes in, when it is not the session checkout (a non-git path such as the scratchpad is ignored: use [read-only:])', /\[tree:\s*([^\]]+)\]/i),
  paths: token('paths', '[paths: a.rs, crates/b]', 'the repo-relative files or folders this writer will edit; required of a writer dispatched while another writer is in flight in the checkout, and of a patch worker', /\[paths:\s*([^\]]+)\]/i),
  pathsUnknown: token('paths: *', '[paths: *]', 'the files are unknown; overlaps every other writer, so it passes only a checkout with no writer in flight', /\[paths:\s*\*\s*\]/i),
  maintainerParallel: token('maintainer-asked-parallel', '[maintainer-asked-parallel: <his words>]', 'a writer whose [paths:] overlap an in-flight writer\'s, only on the maintainer\'s quoted words', /\[maintainer-asked-parallel:\s*[^\]\s][^\]]*\]/i),
  maintainerTree: token('maintainer-asked-tree', '[maintainer-asked-tree: <his words>]', 'a [tree:] that is another registered project\'s checkout, when the brief cites no ticket of that project, only on the maintainer\'s quoted words', /\[maintainer-asked-tree:\s*[^\]\s][^\]]*\]/i),
  maintainerWorktree: token('maintainer-asked-worktree', '[maintainer-asked-worktree: <his words>]', 'a worktree dispatch, only on the maintainer\'s quoted words', /\[maintainer-asked-worktree:\s*[^\]\s][^\]]*\]/i),
  get modelRefresh() {
    return token('model-refresh', modelRefreshForm(localDate(new Date())), `the weekly capability reassessment, on today's local date: a [job: research] brief that names research/models-capability-<the same date>.md (the tag date must equal the file's) and declares [paths:] whose every entry begins with research/ or .ai/decisions/ (with the slash: a bare .ai/decisions fails) or is .ai/config.yml or .ai/model-lineup.json, for example ${REFRESH_PATHS_TAG}; it passes a stale capability table`, /\[model-refresh:\s*(\d{4}-\d{2}-\d{2})\s*\]/i);
  },
  lessonsChecked: token('lessons-checked', '[lessons-checked: L-R01, L-S02]', 'rendering, performance, asset or streaming work cites the framework lessons it checked, or `[lessons-checked: none apply: <why>]`', /\[lessons-checked:\s*([^\]]*)\]/i),
  rulingsChecked: token('rulings-checked', '[rulings-checked: <q inbox or q fts run, or inbox ids read>]', 'a design or plan brief cites the inbox search for maintainer rulings it made first, or `[rulings-checked: none apply: <why>]`', /\[rulings-checked:\s*[^\]\s][^\]]*\]/i),
  frameworkChecked: token('framework-checked', '[framework-checked: <CRATES.md rows or crate surfaces read, per mechanism>]', 'in a repo that uses a framework with a crate index: a plan (in the plan text at plan-mode exit), a plan or design brief, or a build, fix, greenfield, targeted-change or refactor brief that mentions kerb, curb, edge, border, marking, stripe, path, road, junction, surface, ground or mesh names the indexed crates it read for each mechanism it proposes (a crate that exists in the index), or `[framework-checked: none apply: <why>]`', /\[framework-checked:\s*([^\]\s][^\]]*)\]/i),
  priorWorkChecked: token('prior-work-checked', '[prior-work-checked: <stashes, untracked files, patches, switched-off features read>]', 'a build or fix brief in a checkout holding untracked source files or stashes under its [paths:] names what it read of them and how each is used, merged or reported (KIT-T1553)', /\[prior-work-checked:\s*[^\]\s][^\]]*\]/i),
  optionsChecked: token('options-checked', '[options-checked: none apply: <why>]', 'in the questionnaire text: the decisions and open tickets that match an option were read and none governs it', /\[options-checked:\s*none apply\b[:\s-]*\S[^\]]*\]/i),
  optionsCheckedIds: token('options-checked (ids)', '[options-checked: RDG-D052, RDG-D137 govern this; no other recorded decision applies]', 'in the questionnaire text: names the decisions that govern the options (at least one id the store holds in force); the option-label matches are cleared, the tag text is never matched or required to be described, and a decision whose clause the question restates still blocks until the tag or the question names its id', new RegExp(`\\[options-checked:[^\\]]*\\b${ID_CITE_SRC}[^\\]]*\\]`, 'i')),
  waitChecked: token('wait-checked', '[wait-checked: <the maintainer\'s recorded time budget, or why none applies>]', 'in the question text: a recommended option or the summary that offers to accept a wait over 60 seconds names the maintainer\'s recorded time budget for it, or says why none applies (question-wait)', /\[wait-checked:\s*[^\]\s][^\]]*\]/i),
  bundleChecked: token('bundle-checked', '[bundle-checked: <why the label is one decision, or where each part is explained>]', 'in the question text: an option label such as "Accept all four" or "All of the above" is one decision on purpose, or its parts are explained elsewhere (question-bundle)', /\[bundle-checked:\s*[^\]\s][^\]]*\]/i),
  conformanceNotAffected: token('conformance', '[conformance: not affected: <why>]', 'the work cannot move a framework default; otherwise the brief names the conformance test', /\[conformance:\s*not affected\b[:\s-]*\S[^\]]*\]/i),
  uiFrameworkChecked: token('ui-framework-checked', '[ui-framework-checked: <rg-ui mechanism reused, or why none applies>]', 'UI sizing or layout work states the framework mechanism it reuses', /\[ui-framework-checked:\s*[^\]\s][^\]]*\]/i),
  notProcedural: token('not-procedural', '[not-procedural: <why the asset is hand-made or one fixed mesh>]', 'a brief that sends an asset for critique without naming 12 or more seeds says why the asset is not generated (seeds-for-critique, KIT-T1784)', /\[not-procedural:\s*[^\]\s][^\]]*\]/i),
  tests: token('tests', '[tests: troubleshoot <the fault>]', 'in a Cargo workspace a targeted test (one named test or test file) needs no tag; a brief that orders a whole suite says why: `[tests: troubleshoot <the fault>]`, or `[tests: periodic batch]` for the coordinator\'s own batch run; without a tag a brief orders no whole suite; what a change touched is tested before its commit (KIT-D195)', /\[tests:\s*(?:troubleshoot\s+[^\]\s][^\]]*|periodic batch\s*)\]/i),
  testsSignoff: token('tests-signoff', '[tests-signoff: <his quoted words or the questionnaire answer>]', 'in a repo that uses rapid-game a brief that orders a whole suite carries the maintainer\'s sign-off, his words or the questionnaire answer naming what runs (RDG-D065); a targeted test (one named test or test file) needs no tag; `[tests: troubleshoot]` and `[tests: periodic batch]` do not pass there', /\[tests-signoff:\s*[^\]\s][^\]]*\]/i),
  testsNone: token('tests: none', '[tests: none]', 'the brief touches nothing a test covers: it orders no test run and names `cargo check` as the verification', /\[tests:\s*none\s*\]/i),
  maintainerWords: token('maintainer-words', '[maintainer-words: "<his sentence>"]', 'a feature or request brief quotes the maintainer', /\[maintainer-words:\s*[^\]\s][^\]]*\]/i),
  reuses: token('reuses', '[reuses: <existing mechanism>]', 'a variant of an existing feature names what it reuses, or `[reuses: none: <why>]`', /\[reuses:\s*[^\]\s][^\]]*\]/i),
  handoffWaived: token('handoff-waived', '[handoff-waived: <reason>]', 'replace an agent flagged for waste although it wrote no handoff (only when the handoff is impossible)', /\[handoff-waived:\s*[^\]\s][^\]]*\]/i),
  writeHandoff: token('write-handoff', '[write-handoff]', 'the one message an agent retired for waste is resumed with: its handoff request', /\[write-handoff\]/i),
  emergency: token('emergency', '[emergency: <why only he can answer it now>]', 'in the question text, between quiet_hours (default 23:00 to 09:00): a question only the maintainer can answer, in an emergency, while quiet_hours_emergency is not false (quiet-hours)', /\[emergency:\s*[^\]\s][^\]]*\]/i),
  reAsk: token('re-ask', '[re-ask: <reason>]', 'ask a question another session already asked and nobody resolved (in the question text)', /\[re-ask:\s*[^\]]+\]/i),
  cleanRoom: token('clean-room', '[clean-room: rewriting from the manual, never the source]', 'clean-room work, on a line of its own or after other tags: the agent\'s q code, sym, file and lines calls carry --clean-room, q fts and code-graph are refused, and no tool reads a file in the project\'s closed_paths', /(?:^|\n)[ \t]*(?:\[[^\]\n]*\][ \t]*)*\[clean-room:\s*[^\]\s<][^\]]*\]/i),
};

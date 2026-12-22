// agent-gate-guide.mjs — what a subagent does INSTEAD of the shell forms two gates refuse, in one place (KIT-T1439): the
// one-file-search gate (a pattern search of one named file) and the source-shell-write gate (a shell write of source, a git
// call that stashes the shared work tree). The SubagentStart hook hands GATE_GUIDE to every subagent whatever its type, so
// a `general-purpose` writer, which has no agent definition, still learns it before its first call; the block texts reuse
// the pieces at the moment of the mistake.
//
//   REPLACEMENT_TABLE four lines, one per refused intent (pattern in one file, excerpt, saved run output, tree or store item); the
//                     agent definitions open with replacementTableText() and GATE_GUIDE starts with it (KIT-T1720)
//   useSearch / useRead / useTree / useStore / useRunResult   the one `USE:` line every refusal prints under the refused command
//   readRange(text, file) -> the Read offset and limit a head, tail, sed -n or awk line read asked for, or null
//   linesRange(text)      -> the `q lines --range` value of the same read, the drop-in for a shell segment ('A-B' when unknown)
//   GATE_GUIDE        lines handed to a subagent at start
//   TEST_STATUS_FORM  the test call with its exit status that the hook-run gate can read (KIT-T2163)
//   PROBE_ROUTE       where a probe that runs a kit hook goes (KIT-T2165)
//   buildsRunLine(writer)  the `builds --run` line carrying one agent's writer name (KIT-T2165)
//   BUILD_ROUTES      build-then-measure, git beside an environment change, where a cargo target folder lies (KIT-T2170)
//   DECISION_SEARCH_STEP  the command that lists the recorded decisions a question must cite; the main thread's orientation
//                         (orient.mjs) names it before a questionnaire draft (KIT-T1645)
//   QUESTION_DRY_RUN  the subagent guide's line: that search before the draft, then the dry run of every questionnaire gate
//   BASELINE_ROUTE    the ways to learn "does this fail without my change?" in a checkout other writers share
//   editToolLine(path)           -> the Edit tool line that replaces a shell write of an existing `path`
//   writeToolLine(path)          -> the Write tool line that replaces a shell write that creates `path`

import { shimmedCommand } from './build-wrap.mjs';

export const BASELINE_ROUTE = [
  'A baseline (does it fail without my change?) is never a stash of the shared tree:',
  '  1. take it before your first edit, or read the number the last commit message or the ticket Notes already records;',
  '  2. read the old code with `git show HEAD:<path>` (a read);',
  '  3. stash only files you wrote: `git stash push -m <note> -- <each file you wrote>`, run the check, `git stash pop` (a bare stash, a directory or a glob is refused while another writer is live);',
  '  4. otherwise raise it to the coordinator, who runs it when no other writer is live.',
];

export const DECISION_SEARCH_STEP = 'q gates question --check-text "<q>"';

export const QUESTION_DRY_RUN = [
  `Before an AskUserQuestion, before you draft it: \`${DECISION_SEARCH_STEP}\` (q = the question) and \`--check "<option label>"\``,
  'list the recorded decisions and open tickets it must cite (read each with `q show <id>`); then write the draft to a scratch',
  'file and run `q gates question --draft <file.json>` ({ "summary": "<text above the call>", "questions": [...] }); it prints',
  'EVERY failing questionnaire check at once, each with its fix. The real call is refused once with the same list.',
].join(' ');

export const REPLACEMENT_TITLE = '=== REFUSED SHELL SEARCH OR READ? CALL THIS INSTEAD (one line per intent) ===';

export const REPLACEMENT_TABLE = [
  '- A pattern in ONE named file: `q code <text> --dir <file>` (q scans any file, indexed or not); never a shell grep, rg, awk or sed.',
  '- An excerpt of ONE named file or saved log: the Read tool, file_path, offset and limit; inside a shell command `q lines <file> --range A-B` (-N: the last N); never head, tail, sed -n or cat.',
  '- A saved run output under target/: `builds --result <run id>` (exit, time, output tail), or the Read tool with offset and limit on that file.',
  '- A tree, directory or glob: `q code <text>`, `q sym <name>`, `q file <glob>`; a work-store item (.ai): `q show <id>`.',
];

export const replacementTableText = () => [REPLACEMENT_TITLE, ...REPLACEMENT_TABLE].join('\n');

export const TEST_STATUS_FORM = 'set -o pipefail; node hooks/<name>.test.mjs 2>&1 | grep -E \'FAIL|failed\'; echo "exit=$?"';

export const PROBE_ROUTE = 'A probe that runs a kit hook goes in a named test file (`hooks/<name>.test.mjs`, using `hook()` of test-harness.mjs; delete a temporary one after), never a scratch script: check hook-entry-run refuses that.';

const RUN_FORM = 'builds --run "<command>" --out target/<file> --timeout 170 --tool-timeout 180';

/** The `builds --run` line for one agent: the call with the writer-name prefix build-wrap accepts (`writer`: its id). */
export const buildsRunLine = (writer) => (writer
  ? `- A \`builds --run\` or \`--wait\` call carries your writer name in front, with no git command in the same call: \`${shimmedCommand(RUN_FORM, 'Bash', undefined, writer)}\` (check build-wrap).`
  : '');

export const BUILD_AND_MEASURE_FORM = 'cargo build --release && <measure command>';
export const BUILD_ROUTES = [
  `- Build then measure is one chain, \`${BUILD_AND_MEASURE_FORM}\`: no \`;\` and no pipe or filter on the build, so a build that did not run stops the chain before the old binary is measured.`,
  '- A git call goes in a call of its own, never after `export` or another environment assignment (check source-shell-write).',
  '- A cargo target folder lies inside the Rust workspace the build runs in (or outside every source tree): one elsewhere in an enclosing repo is refused.',
];

export const GATE_GUIDE = [
  REPLACEMENT_TITLE,
  ...REPLACEMENT_TABLE,
  'Shell forms the kit refuses, and what to call instead (check ids one-file-search, store-grep, source-shell-write):',
  '- One named file: Read (file_path, offset, limit) shows it; `q code <text> --dir <file>` searches it. Never `grep`, `rg`, `awk \'/x/\'` or `sed -n \'/x/p\'` on it in Bash. A folder of logs (target/) is `q code <text> --dir <folder>`.',
  '- A `.ai` work-store item (ticket, decision, question, note) is `q show <id>`, never the Grep tool or a shell read on its path (check store-grep); a long one: `q show <id> > <scratchpad>/<id>.md`, then Read that copy.',
  '- A directory, tree or glob: `q code <text> [--path <dir>] [--lang <l>] [--regex -i -w -C 2]`, `q sym <name>`, `q file <glob>`.',
  '- A saved log or build output is one named file: Read it (offset, limit) or search it with `q code <text> --dir <file>`, in a call after the Bash call that wrote it; never grep, sed, awk or tail it in Bash.',
  '- Filtering a command\'s own output inline stays allowed, with no file in between: `cargo test 2>&1 | grep -E \'test result|FAILED\' | tail -20`.',
  `- A test call's exit status: \`${TEST_STATUS_FORM}\`; never \`\${PIPESTATUS[0]}\`, another indexed or operator expansion, or a filler heredoc (check hook-entry-run refuses a command it cannot read).`,
  '- Never gated, because q has no index there: a grep run on a remote host (`ssh host \'grep -n x file\'`) and any path outside every registered codebase (temp dirs, scratchpads, home files).',
  '- Changing source: the Edit tool (old_string, new_string; replace_all for a rename) or the Write tool. Never sed -i, perl -i, a redirect, tee, a heredoc or `node -e` on a repo file.',
  '- An edit and the test or build run that measures it go in separate messages, edit first: a run sent beside a refused or late edit measures the old tree.',
  `- ${PROBE_ROUTE}`,
  ...BUILD_ROUTES,
  ...BASELINE_ROUTE.map((line, i) => (i === 0 ? `- ${line}` : line)),
  `- ${QUESTION_DRY_RUN}`,
  'On any hook block your next reply says whether it was a process failure, a kit bug, a known kit bug or a gate too strict (`gate-strictness mark <check-id> stopped "<what>"`); never retry or route around it.',
];

const RUN_RESULT = "a run's output: builds --result <run id> (exit, time and output tail)";
const USE = 'USE:';

// The Read arguments the refused command asked for: `sed -n 20,70p`, `sed -n 12p`, `awk 'NR>=10 && NR<=20'`, `awk 'NR==5'`, `head -n 40`, `tail -n 30`.
const SED_RANGE = /\bsed\s+-n\s+['"]?(\d+),(\d+)p/;
const SED_LINE = /\bsed\s+-n\s+['"]?(\d+)p/;
const AWK_RANGE = /\bNR\s*>=?\s*(\d+)\s*&&\s*NR\s*<=?\s*(\d+)/;
const AWK_LINE = /\bNR\s*==\s*(\d+)/;
const HEAD_COUNT = /\bhead\s+(?:-n\s*)?-?(\d+)/;
const TAIL_COUNT = /\btail\s+(?:-n\s*)?-?(\d+)/;
export function readRange(text, file) {
  const span = (from, to) => `offset ${from}, limit ${Number(to) - Number(from) + 1}`;
  const source = String(text || '');
  let m;
  if ((m = SED_RANGE.exec(source)) || (m = AWK_RANGE.exec(source))) return span(m[1], m[2]);
  if ((m = SED_LINE.exec(source)) || (m = AWK_LINE.exec(source))) return span(m[1], m[1]);
  if ((m = HEAD_COUNT.exec(source))) return `offset 1, limit ${m[1]}`;
  if ((m = TAIL_COUNT.exec(source))) return `offset = its line count (wc -l ${file}) minus ${m[1]}`;
  return null;
}

// The `q lines --range` value of the same request, the drop-in for the shell segment: `20-70`, `12`, `1-40`, `-30`.
export function linesRange(text) {
  const source = String(text || '');
  let m;
  if ((m = SED_RANGE.exec(source)) || (m = AWK_RANGE.exec(source))) return `${m[1]}-${m[2]}`;
  if ((m = SED_LINE.exec(source)) || (m = AWK_LINE.exec(source))) return m[1];
  if ((m = HEAD_COUNT.exec(source))) return `1-${m[1]}`;
  if ((m = TAIL_COUNT.exec(source))) return `-${m[1]}`;
  return 'A-B';
}

const shellLines = (file, texts) => `; inside a shell command: q lines ${JSON.stringify(file)} --range ${texts.map(linesRange).find((r) => r !== 'A-B') || 'A-B'}`;

/** The USE line of a refused pattern search of one file: the exact q command; a saved log or run output adds the run-result form. */
export const useSearch = (exact, log) => (log ? `${USE} ${exact}; ${RUN_RESULT}` : `${USE} ${exact}`);

/** The USE line of a refused excerpt read of one file, with the range the command asked for (`texts`: the command, then its chain). */
export function useRead(file, texts, log) {
  const range = texts.map((t) => readRange(t, file)).find(Boolean) || 'offset and limit for the lines wanted';
  return log
    ? `${USE} the Read tool on that log, file_path ${JSON.stringify(file)}, ${range}${shellLines(file, texts)}; ${RUN_RESULT}`
    : `${USE} Read tool: file_path ${JSON.stringify(file)}, ${range}${shellLines(file, texts)}`;
}

/** The USE line of a refusal of a tree-wide search: the exact q code line, or its general form. */
export const useTree = (exact, q) => `${USE} ${exact || `node "${q}" code <text> [--path <dir>]  (or q sym <name>, q file <glob>)`}`;

/** The USE line of a refused search or read of the work store: the item by id, else the full-text search. */
export const useStore = (show, fts, q) => (show
  ? `${USE} ${show}  (a pattern inside it: ${show} > <scratchpad file>, then the Grep tool on that copy)`
  : `${USE} ${fts || `node "${q}" fts <terms>`}`);

export const useRunResult = `${USE} builds --result <run id>  (the run's exit, time and output tail; the id is the one \`builds --run\` printed)`;

export const writeToolLine = (path) => `Write tool: file_path ${JSON.stringify(path)}, content (the whole new file).`;

export const editToolLine = (path) => `Edit tool: file_path ${JSON.stringify(path)}, old_string -> new_string for each substitution (replace_all: true for a global s///g); one Edit per file.`;

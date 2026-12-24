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
//   buildPrefixLine(writer)  in a Cargo repo, the writer name and the PATH shim to paste before a build (KIT-T2241)
//   BUILD_ROUTES      build-then-measure and where a cargo target folder lies (KIT-T2170)
//   DECISION_SEARCH_STEP  the command that lists the recorded decisions a question must cite; the main thread's orientation
//                         (orient.mjs) names it before a questionnaire draft (KIT-T1645)
//   BASELINE_ROUTE    the ways to learn "does this fail without my change?" in a checkout other writers share
//   editToolLine(path)           -> the Edit tool line that replaces a shell write of an existing `path`
//   writeToolLine(path)          -> the Write tool line that replaces a shell write that creates `path`

import { shimmedCommand } from './build-wrap.mjs';
import { FILE_HARD } from './limits.mjs';

export const BASELINE_ROUTE = [
  'A baseline (does it fail without my change?) is never a stash of the shared tree:',
  '  1. take it before your first edit, or read the number the last commit message or the ticket Notes already records;',
  '  2. read the old code with `git show HEAD:<path>` (a read);',
  '  3. stash only files you wrote: `git stash push -m <note> -- <each file you wrote>`, run the check, `git stash pop` (a bare stash, a directory or a glob is refused while another writer is live);',
  '  4. otherwise raise it to the coordinator, who runs it when no other writer is live.',
];

export const DECISION_SEARCH_STEP = 'q gates question --check-text "<q>"';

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

/** A Cargo repo's one build line for a subagent: the whole prefix build-wrap accepts, for cargo and builds calls alike. */
export const buildPrefixLine = (writer) => (writer
  ? `- Paste before any cargo or \`builds --run\`/\`--wait\` command, no git in that call: \`${shimmedCommand('cargo build', 'Bash', undefined, writer).replace(/\s*cargo build$/, '')}\` (check build-wrap).`
  : '');

export const CONFLICT_AND_SIZE_LINE = `- A conflict: Edit the markers, \`git add\`; never checkout \`--theirs\`/\`--ours\`. Past ${FILE_HARD} lines: a new module.`;

/** The accepted form of a cargo call for one writer (`writer`: session|agent), as build-wrap prints it on refusal. */
export const cargoCallLine = (writer) => (writer
  ? `- A foreground cargo call carries this prefix: \`${shimmedCommand('cargo build', 'Bash', undefined, writer)}\` (check build-wrap).`
  : '');

export const BUILD_AND_MEASURE_FORM = 'cargo build --release && <measure command>';
export const BUILD_ROUTES = [
  `- Build then measure is one chain, \`${BUILD_AND_MEASURE_FORM}\`: no \`;\`, pipe or filter on the build.`,
  '- A cargo target folder lies inside the workspace being built, or outside every source tree.',
];

// Ordered by how often a gate refuses the act: source writes, then search and read, builds, hook runs.
export const GATE_GUIDE = [
  REPLACEMENT_TITLE,
  ...REPLACEMENT_TABLE,
  '- Changing source: the Edit tool (replace_all for a rename) or Write; never sed -i, perl -i, a redirect, tee, a heredoc or `node -e` on a repo file.',
  '- A git call goes in a call of its own, never after `export`, `set` or another environment assignment (check source-shell-write).',
  '- A saved log is one named file: search it in a call after the one that wrote it; a folder of logs (target/) is `q code <text> --dir <folder>`.',
  '- Filtering a command\'s own output inline stays allowed, with no file in between: `cargo test 2>&1 | grep -E \'FAILED\'`.',
  '- Never gated, because q has no index there: a grep run on a remote host and any path outside every registered codebase.',
  '- A long work-store item: `q show <id> > <scratchpad>/<id>.md`, then Read that copy (check store-grep).',
  ...BUILD_ROUTES,
  CONFLICT_AND_SIZE_LINE,
  `- A test call's exit status: \`${TEST_STATUS_FORM}\`; never \`\${PIPESTATUS[0]}\` or a filler heredoc (check hook-entry-run).`,
  '- An edit and the test or build run that measures it go in separate messages, edit first.',
  `- ${PROBE_ROUTE}`,
  '- A baseline (does it fail without my change?) is never a stash of the shared tree: take it before your first edit, read `git show HEAD:<path>`, or stash only files you wrote, by name; else ask the coordinator.',
  '- A gate that stopped reasonable work is recorded: `gate-strictness mark <check-id> stopped "<what>"`.',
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

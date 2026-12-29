// one-file-search.mjs — a pattern search of ONE named file with a text tool (KIT-D134, KIT-T1342). `q code <text> --dir <file>`
// answers it for any file (indexed, gitignored, outside the repo) and the Read tool shows the file, so the retrieval gate
// blocks the shell form. A line-range read of one named file (head, a non-following tail, `sed -n 1,40p`) is Read's, and is
// blocked the same way (KIT-T1551), as is a cat of one file piped into such a read (KIT-T1657); cat of a whole file, a cat that
// feeds another program, and any command's own output filtered through head or tail stay allowed.
//
//   oneFileSearch(tool, argv, { git }) -> { files, pattern } | null   grep/rg/ag/ack, git grep, `sed -n '/x/p'`, an awk regex
//                                                                      pattern (any awk over a log), Select-String; `tool` is
//                                                                      the awk family's canonical 'awk' (awkTool)
//   readsOneFile(tool, argv) -> { files } | null                        head, tail (not -f/-F), `sed -n` or `awk 'NR==n'` of one named file
//   readFileMsg({ command, files, q }) -> string                        the block text for that read
//   fedFile(tool, argv) -> path | null                                  the one named file a cat/head/tail/type/sed-range reads (it feeds `| grep`)
//   fedSearch(tool, argv, file) -> { files, pattern } | null            the grep that filters that file
//   fedRead(tool, argv, file) -> { files } | null                       the head/tail/sed/awk line read of that file
//   exemptFiles(files, { root, cwd }) -> boolean                        session scratch and files outside every adopted repo, never a dependency file
//   oneFileMsg({ command, files, pattern, q, root, cwd }) -> string    the block text with the exact q equivalent
//     both messages print the intent's one `USE:` line under the refused command (agent-gate-guide.mjs, KIT-T1720)
//     both messages take `chain` (the whole call) and `named` (the files as written) to name a segment that wrote the file;
//     for a log or build output both lead with q code on that file (TEST_LOG_PATTERN when no pattern was searched); a
//     line-range read of target/broker/finished.log leads with `builds --result <id>` and the Read tool by offset (KIT-T1686)

import { grepTargetsOnlyFiles, searchPaths, targetsOnlyFiles, isConcreteFile } from './search-targets.mjs';
import { fileOperands } from './store-search.mjs';
import { quote, indexEquivalent } from './index-answerable.mjs';
import { registryFileTarget, registryLine } from './registry-target.mjs';
import { targetsOnlyScratch } from './pipe-tree-search.mjs';
import { targetsOutsideRepos } from './search-outside.mjs';
import { readRange, useRead, useRunResult, useSearch } from '../../lib/agent-gate-guide.mjs';
import { producerLines } from './chain-producer.mjs';
import { awkArgs, awkRegex } from './awk-program.mjs';
import { cdTarget, segments } from '../../lib/shell-segments.mjs';

const GREP = /^(?:grep|egrep|fgrep|rg|ag|ack)$/;
const PLAIN_GREP = /^(?:grep|egrep|fgrep)$/;
const SED_QUIET = /^-[A-Za-z]*n[A-Za-z]*$|^--(?:quiet|silent)$/;
const SED_IN_PLACE = /^-[A-Za-z]*i|^--in-place/;
const SED_SCRIPT_FLAG = /^-[A-Za-z]*[ef]$|^--(?:expression|file)\b/;
const ADDRESS_PATTERN = /^\s*\/((?:[^/\\]|\\.)+)\//;
const PS_PATH = /^-(?:literal)?path$/i;
const PS_PATTERN = /^-pattern$/i;
const COUNT_ARG = /^\d+$/;
const unquote = (a) => a.replace(/^["']|["']$/g, '');
const flagValue = (argv, name) => unquote(argv[argv.findIndex((a) => name.test(a)) + 1] || '');

function sedAddressSearch(argv) {
  const flags = argv.filter((a) => a.startsWith('-'));
  if (!flags.some((a) => SED_QUIET.test(a)) || flags.some((a) => SED_IN_PLACE.test(a) || SED_SCRIPT_FLAG.test(a))) return null;
  const [script = '', ...files] = argv.filter((a) => !a.startsWith('-')).map(unquote);
  const address = ADDRESS_PATTERN.exec(script);
  return address && targetsOnlyFiles(files) ? { files, pattern: address[1], regex: true } : null;
}

// An awk program over named files searches them when a pattern selects lines by a regex (`/x/`, `$2 ~ /x/`, `!/x/`); over a
// saved log or build output any program does (KIT-T1617). `filter` is the program, piped onto the producer in the block.
function awkSearch(argv) {
  const parsed = awkArgs(argv);
  if (!parsed || !targetsOnlyFiles(parsed.files)) return null;
  const { program, files } = parsed;
  const pattern = awkRegex(program);
  const filter = `awk ${quote(program)}`;
  if (pattern) return { files, pattern, regex: true, filter };
  return files.some((f) => LOG_FILE.test(f)) ? { files, pattern: null, regex: false, filter } : null;
}

function powershellSearch(argv) {
  const named = flagValue(argv, PS_PATH).split(',').map(unquote).filter(Boolean);
  const positionals = argv.filter((a) => !a.startsWith('-')).map(unquote);
  const byFlag = flagValue(argv, PS_PATTERN);
  const files = named.length ? named : positionals.slice(byFlag ? 0 : 1);
  const pattern = byFlag || positionals[0] || null;
  return targetsOnlyFiles(files) ? { files, pattern, regex: true } : null;
}

export function oneFileSearch(tool, argv, { git = false } = {}) {
  if (GREP.test(tool) || git) {
    const files = searchPaths(argv, { git });
    const named = PLAIN_GREP.test(tool) && !git ? grepTargetsOnlyFiles(files, argv) : targetsOnlyFiles(files);
    return named ? { files, pattern: null, regex: false } : null;
  }
  if (tool === 'sed') return sedAddressSearch(argv);
  if (tool === 'awk') return awkSearch(argv);
  return tool === 'select-string' || tool === 'sls' ? powershellSearch(argv) : null;
}

const FOLLOW_FLAG = /^-[A-Za-z]*[fF]|^--follow\b/;
const FINISHED_LOG_FILE = /(?:^|[\\/])target[\\/]broker[\\/]finished\.log$/;

// The broker's end-of-run stream: a Monitor follows it with `tail -F target/broker/finished.log | grep --line-buffered <id>`
// (KIT-D115). A stream has no past to search, so q cannot stand in for it.
const followsFinishedLog = (tool, argv, file) => tool === 'tail' && argv.some((a) => FOLLOW_FLAG.test(a)) && FINISHED_LOG_FILE.test(file);

export function fedFile(tool, argv) {
  const readers = /^(?:cat|head|tail|type|get-content|gc)$/.test(tool);
  if (!readers && tool !== 'sed') return null;
  const operands = fileOperands(tool, argv).filter((a) => !COUNT_ARG.test(a));
  const file = operands.length === 1 && isConcreteFile(operands[0]) ? operands[0] : null;
  return file && !followsFinishedLog(tool, argv, file) ? file : null;
}

const LINE_READERS = /^(?:head|tail)$/;
// An awk program that only selects lines by number and prints them: `NR==377`, `NR>=10 && NR<=20 {print NR": "$0}`.
const LINE_TEST = String.raw`F?NR\s*(?:==|>=|<=|>|<)\s*\d+`;
const PRINT_ONLY = String.raw`\{\s*print(?:\s+(?:\$0|F?NR|"[^"]*"|,|\s)*)?\s*;?\s*\}`;
const AWK_LINE_READ = new RegExp(String.raw`^\s*${LINE_TEST}(?:\s*(?:&&|\|\|)\s*${LINE_TEST})*\s*(?:${PRINT_ONLY})?\s*$`);
function awkLineRead(argv) {
  const parsed = awkArgs(argv);
  if (!parsed) return null;
  const { program, files } = parsed;
  return AWK_LINE_READ.test(program) && files.length === 1 && isConcreteFile(files[0]) ? { files, pattern: null, regex: false } : null;
}

/**
 * A line-range read of ONE named file with a shell text tool: `head`, a `tail` that does not follow, a quiet `sed -n` range or
 * line, or an awk program that selects lines by number (KIT-T1600). The Read tool (offset, limit) does it. A read of a
 * command's own output has no file operand and is no match.
 */
export function readsOneFile(tool, argv) {
  if (tool === 'awk') return awkLineRead(argv);
  const flags = argv.filter((a) => a.startsWith('-'));
  if (tool === 'sed' && (!flags.some((a) => SED_QUIET.test(a)) || flags.some((a) => SED_IN_PLACE.test(a) || SED_SCRIPT_FLAG.test(a)))) return null;
  if (tool !== 'sed' && !LINE_READERS.test(tool)) return null;
  if (tool === 'tail' && flags.some((a) => FOLLOW_FLAG.test(a))) return null;
  const file = fedFile(tool, argv);
  return file ? { files: [file], pattern: null, regex: false } : null;
}

/**
 * A head, a non-following tail, a quiet `sed -n` range or an awk line read with no file operand, fed `file` by the previous
 * segment (`cat f | head -40`), reads that file's lines (KIT-T1657); a reader that names a file of its own is no match.
 */
export function fedRead(tool, argv, file) {
  const positionals = argv.filter((a) => !a.startsWith('-'));
  const operandless = tool === 'awk' ? awkArgs(argv)?.files.length === 0
    : tool === 'sed' ? positionals.length === 1
      : LINE_READERS.test(tool) && fileOperands(tool, argv).filter((a) => !COUNT_ARG.test(a)).length === 0;
  return operandless ? readsOneFile(tool, [...argv, file]) : null;
}

// The runner's end-of-run log: one line per run, grown past the Read tool's size limit; read one run, or its end by offset (KIT-T1686).
const finishedLogLines = (file) => [
  `${file} is the build runner's end-of-run log, one line per run. FIRST:`,
  '  The last ended runs: builds --ended [N]  (run id, exit, time, agent, command).',
  '  One run: builds --result <run id>  (its exit, its time and the tail of its output).',
  `  Its last lines: Read tool, file_path ${JSON.stringify(file)}, offset = its line count (wc -l ${file}) minus the lines wanted;`,
  '  the whole file is past the Read tool\'s size limit, so always give an offset.',
  '',
];

export function readFileMsg({ command, files, q, chain = command, named = files }) {
  const finished = files.length === 1 && FINISHED_LOG_FILE.test(files[0]);
  const log = isLog(files) && !finished;
  const readLog = `node "${q}" code ${quote(TEST_LOG_PATTERN)} --regex --dir ${quote(files[0])} -C ${LOG_CONTEXT_LINES}`;
  return [
    '',
    'BLOCKED: a line-range read of a named file with a shell text tool (Read shows any line range of it).',
    `  ${trunc(command)}`,
    '',
    finished ? useRunResult : useRead(files[0], [command, chain], log),
    '',
    ...(finished ? finishedLogLines(files[0]) : log ? logLeadLines(readLog) : []),
    ...producerLines({ command: chain, files: named, filter: 'tail -n 40', then: `the Read tool on ${named[0]}` }),
    'Instead, call a tool, not Bash:',
    `  Read tool: file_path ${JSON.stringify(files[0])}, offset and limit for the lines wanted (the end of a file: its last lines by offset).`,
    `  ${chainedLine(command, chain)}`,
    `To search it: node "${q}" code <text> --dir ${quote(files[0])}.`,
    '',
    "Still allowed: filtering a command's own output (cargo test 2>&1 | tail -20), tail -f / -F following a running log,",
    `${STILL_ALLOWED}.`,
    '',
  ].join('\n');
}

/**
 * A grep-family, Select-String, `sed -n '/x/…'` or `awk '/x/'` search with no file operand, fed `file` by the previous segment,
 * searches that file (KIT-T1606 adds the sed and awk address forms).
 */
export function fedSearch(tool, argv, file) {
  if (GREP.test(tool)) return searchPaths(argv).length === 0 ? { files: [file], pattern: null, regex: false } : null;
  const positionals = argv.filter((a) => !a.startsWith('-'));
  if (tool === 'sed') return positionals.length === 1 ? sedAddressSearch([...argv, file]) : null;
  if (tool === 'awk') return awkArgs(argv)?.files.length === 0 ? awkSearch([...argv, file]) : null;
  const pathless = !argv.some((a) => PS_PATH.test(a)) && positionals.length <= 1;
  return (tool === 'select-string' || tool === 'sls') && pathless ? { files: [file], pattern: flagValue(argv, PS_PATTERN) || unquote(positionals[0] || '') || null, regex: true } : null;
}

export function exemptFiles(files, { root, cwd }) {
  if (registryFileTarget(files.join(' '))) return false;
  return targetsOnlyScratch(files) || targetsOutsideRepos(files, root, cwd);
}

function equivalentLine({ command, files, pattern, regex, q, root, cwd }) {
  const dependency = registryFileTarget(files.join(' '));
  if (dependency) return registryLine(dependency.spec, pattern, q);
  const exact = indexEquivalent(command, { qPath: q, root, cwd, file: true });
  if (exact) return exact.q;
  const text = pattern ? quote(pattern) : '<text>';
  return `node "${q}" code ${text}${regex ? ' --regex' : ''} --dir ${files.length === 1 ? quote(files[0]) : '<file>'}`;
}

const MSG_WIDTH = 120;
const trunc = (s) => (s.length > MSG_WIDTH ? `${s.slice(0, MSG_WIDTH - 3)}...` : s);

const LOG_FILE = /\.(?:log|txt|out|err)$|(?:^|[\\/])target[\\/]/i;
const isLog = (files) => files.some((f) => LOG_FILE.test(f));
// The lines of a test log that say how a run went, and the lines after each hit that carry the assertion (KIT-T1648).
export const TEST_LOG_PATTERN = 'FAIL|panicked|test result';
const LOG_CONTEXT_LINES = 5;

// What the gate leaves open: a grep on a remote host, a command's own output (stated beside it) and any path outside every registered codebase.
const STILL_ALLOWED = "a grep on a remote host (ssh host 'grep ...') and any path outside every registered codebase (scratchpads, temp dirs, home files)";

// A saved log or build output leads with q code on that one file, then the Read tool and the inline filter.
const logLeadLines = (exact) => [
  'This is a log or build output. FIRST: q code on that one file (it scans any file on demand), in a call of its own after the Bash call that wrote it:',
  `  ${exact}`,
  "  or the Read tool (offset, limit); next time filter the producing command inline (cargo test 2>&1 | grep -E 'FAIL|panicked|test result').",
  '',
];

// An awk program over a log that selects by no pattern (`{print NR": "substr($0,1,260)}`) reads lines: the Read tool numbers each
// line and cuts a long one itself, so it is named first, with the range the chain asked for (KIT-T1690).
const lineReadLeadLines = (file, chain) => [
  'This reads lines of a log, not a search. FIRST, a tool call of its own:',
  `  Read tool: file_path ${JSON.stringify(file)}, ${readRange(chain, file) || 'offset and limit for the lines wanted'}  (Read numbers each line and cuts a long one itself).`,
  '  To find lines first: q code <text> --dir <that file> (-C 2 for context).',
  '',
];

const searchedPattern = ({ pattern, command, q, root, cwd }) => pattern || indexEquivalent(command, { qPath: q, root, cwd, file: true })?.pattern || null;

// The gate judges one segment of a chain, but a refusal stops the whole Bash call: when another pipeline of the call does
// work of its own (not a `cd`, not the feed or consumer of the refused segment), the block names it as not run, so it is
// rerun rather than read as empty output (KIT-T1646).
const CHAINED_LINE = 'In a chained command (&&, ;, |) keep the other segments in Bash as written; only the search segment becomes the call above.';

function pipelines(chain) {
  const segs = segments(chain);
  if (segs.ambiguous) return [];
  return segs.reduce((out, s) => {
    if (s.after === '|' && out.length) out[out.length - 1].push(s.text.trim());
    else out.push([s.text.trim()]);
    return out;
  }, []).map((p) => p.filter(Boolean).join(' | ')).filter(Boolean);
}

function chainedLine(command, chain) {
  const refused = command.trim();
  const others = chain ? pipelines(chain).filter((p) => !p.includes(refused) && !cdTarget(p)) : [];
  return others.length
    ? `NOTHING in this call ran: only the segment above is refused, yet ${others.map((p) => `\`${trunc(p)}\``).join(', ')} did not run either. Rerun ${others.length === 1 ? 'it' : 'them'}: keep the other segments in Bash as written; only the refused segment becomes the call above.`
    : CHAINED_LINE;
}

export function oneFileMsg(call) {
  const { command, files, q, chain = command, named = files } = call;
  const log = isLog(files);
  const pattern = searchedPattern(call);
  const lineRead = log && files.length === 1 && Boolean(call.filter) && !call.pattern;
  const testLog = log && !lineRead && !pattern;
  const exact = equivalentLine({ ...call, pattern: testLog ? TEST_LOG_PATTERN : pattern, regex: call.regex || testLog });
  return [
    '',
    lineRead ? 'BLOCKED: a line read of a named log with a text tool (the Read tool shows any line range of it).'
      : 'BLOCKED: a pattern search of a named file with a text tool (q code searches any file; Read shows it).',
    `  ${trunc(command)}`,
    '',
    lineRead ? useRead(files[0], [chain], log) : useSearch(exact, log),
    '',
    ...(lineRead ? lineReadLeadLines(files[0], chain) : log ? logLeadLines(exact) : []),
    ...producerLines({ command: chain, files: named, filter: call.filter || `grep -E ${quote(pattern || '<pattern>')}`, then: call.filter && !call.pattern ? `the Read tool on ${named[0]}` : exact }),
    `Exact equivalent:  ${exact}`,
    ...(files.length > 1 ? ['  --dir takes one path: run it once per file, or scope with --path <dir> when they share one.'] : []),
    'To read lines of it, call the Read tool, not Bash:',
    `  Read tool: file_path ${JSON.stringify(files.length === 1 ? files[0] : '<file>')}, offset and limit for a line range.`,
    `  ${chainedLine(command, chain)}`,
    '',
    'Reading a file or a line range is the Read tool (offset, limit); searching it is q code --dir.',
    `Logs, build output, gitignored or sibling-checkout files: node "${q}" code <text> --dir <path> [-c|-l] [-i] [--regex] [-C 2].`,
    "Still allowed: filtering a command's own output (cargo test 2>&1 | grep -E 'test result|FAILED' | tail -20),",
    `${STILL_ALLOWED}.`,
    'The end of a broker run: `tail -n 0 -F target/broker/finished.log | grep --line-buffered -E "<run ids>"` in one Monitor (docs/wait-rule.md).',
    'If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it (KIT-T236).',
    '',
  ].join('\n');
}

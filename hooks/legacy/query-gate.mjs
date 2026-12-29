#!/usr/bin/env node
// PreToolUse (Bash|PowerShell|Grep) — the RETRIEVAL gate; the Grep tool is judged as the `rg` it is.
// The failure it fixes: an agent hand-greps the .ai/ work store for decisions/tickets/history,
// or greps the source tree to DISCOVER code — instead of querying the layers built
// for exactly that. `q` (the KIT-T004 cache) and `code-graph` (KIT-T012) are faster
// and see the links/graph a raw grep is blind to. Instructions are advisory and a
// blank context blows past them; this closes the shell path so the wrong action is
// impossible, not merely discouraged ("enforcement is hooks, not judgment").
//
//   - a text tool searching/reading the .ai store      -> BLOCK, hand back the `q` query
//   - a recursive / tree-wide source search (discovery) -> BLOCK, hand back code-graph
//   - a search fed a SET of source files through a pipe (find|xargs grep, cat src/*.rs|grep) -> BLOCK (lib/pipe-tree-search.mjs, KIT-T1121)
//   - a pattern search of ONE named non-store file (grep/rg/git grep/sed -n '/x/p'/Select-String, or cat f | grep)
//     -> BLOCK, hand back `q code <text> --dir <file>` or Read (lib/one-file-search.mjs, KIT-D134, KIT-T1342)
//   - a git grep of a REVISION (origin/main, HEAD~2) -> BLOCK, hand back `q code <text> --rev <rev> --path <p>`, which reads
//     the committed files, never the working tree `--dir` reads (lib/git-grep-revision.mjs, KIT-T2033)
//
// ALLOWED:
//   - a grep or read of a config/state file under .ai (q does not index it)
//   - a plain read (cat, head, tail, sed line range) of ONE named file (the Read tool's case)
//   - piped filtering of a command's OUTPUT (`q sql ... | grep x`, `git log | grep y`)
//   - a search of a file outside every adopted repo (a scratchpad log), the Grep tool on ONE file, a variable the command assigns as one literal
//     counting as its value; an unresolvable variable stays blocked and the block names it (search-outside.mjs, KIT-T1157)
//
// exit 2 = block, 0 = allow. No-ops on unadopted repos. Fail-open on any error.

import { dirname, isAbsolute, join, relative, resolve } from 'node:path';
import { realpathSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { AMBIGUOUS_MESSAGE, segments, shellOfTool, shellTokens } from '../lib/shell-segments.mjs';
import { commandLeads } from '../lib/command-leads.mjs';
import { fromCommandWord } from '../lib/command-lead.mjs';
import { fileOperands, hasGlob, isItemPath, isPatternSearch, itemEquivalent } from './lib/store-search.mjs';
import { gitCommand } from '../lib/git-subcommand.mjs';
import { revisionMsg } from './lib/git-grep-revision.mjs';
import { commandCwd } from '../lib/shell-cwd.mjs';
import { searchPaths, targetsOnlyFiles } from './lib/search-targets.mjs';
import { indexEquivalent, quote as quoteArg } from './lib/index-answerable.mjs';
import { buildOutputJudge } from '../lib/build-output.mjs';
import { logSearch } from '../lib/search-log.mjs';
import { classifyCalls } from '../lib/search-shape.mjs';
import { registryLine, registryTarget } from './lib/registry-target.mjs';
import { grepToolCommand } from './lib/grep-tool-command.mjs';
import { grepToolLines, targetedLookLines } from './lib/grep-tool-note.mjs';
import { pipedTreeMsg, pipedTreeSearch, targetsOnlyScratch } from './lib/pipe-tree-search.mjs';
import { exemptFiles, fedFile, fedRead, fedSearch, oneFileMsg, oneFileSearch, readFileMsg, readsOneFile } from './lib/one-file-search.mjs';
import { awkTool } from './lib/awk-program.mjs';
import { useStore, useTree } from '../lib/agent-gate-guide.mjs';
import { loopFileVariable, loopSearchMsg, loopedSearch } from './lib/loop-search.mjs';
import { beforeOuterCloser, withoutRedirects } from './lib/redirect-operands.mjs';
import { resolvedSegments, targetsOutsideRepos, unresolvedTargetNote } from './lib/search-outside.mjs';
import { payload, gitRoot, adopted, pathExcluded, excludeFooter } from '../lib.mjs';
import { FAMILIES } from '../../scripts/code-graph-families.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const KIT = dirname(dirname(dirname(fileURLToPath(import.meta.url))));
const Q = join(KIT, 'scripts', 'q.mjs');
const GRAPH = join(KIT, 'scripts', 'code-graph.mjs');

// Text tools that READ/SEARCH file CONTENT (the wrong path for store + discovery).
const SEARCH = /^(?:grep|egrep|fgrep|rg|ag|ack|sed|[gmn]?awk|findstr|select-string|sls)$/;
const READ = /^(?:cat|head|tail|type|get-content|gc)$/;
const leadsSearch = (cmd) => commandLeads(cmd).some(({ tool, args }) => SEARCH.test(tool) || (tool === 'git' && gitCommand(args).sub === 'grep'));
// Anything in the .ai work store — the data `q` owns. Tickets/decisions/etc. may also
// be referenced bare (a `cd` already inside .ai), so match the store dirs at TOKEN START
// only — `src/notes/` is a legit user directory, not the store (KIT-T056). The
// `projects/<name>/<store>` form covers centralized data roots (no `.ai` in the path).
const STORE = /\.ai[\\/]|(?:^|[\s"'=\\/])\.ai(?=$|[\s"'])|(?:^|[\s"'=])\.?[\\/]?(?:tickets|decisions|inbox|questions|notes)[\\/]|[\\/]projects[\\/][^\\/\s"']+[\\/](?:tickets|decisions|inbox|questions|notes)[\\/]|\b(?:ROADMAP|DECISIONS)\.md\b/i;
// A recursive/tree-wide grep is DISCOVERY ("find me where X is"), the code-graph's job.
const RECURSIVE_FLAG = /(?:^|\s)(?:-[A-Za-z]*[rR][A-Za-z]*|--recursive|--include\b|--include-dir\b)/;
const FILEISH = /\.[A-Za-z0-9]{1,6}$/; // a concrete file arg (has an extension)
const ENV_ASSIGNMENT = /^[A-Za-z_][A-Za-z0-9_]*=/; // `FOO=1 rg x crates/` runs rg: the prefix names no tool
// Extensions where code-graph resolves the MODULE graph (JS/TS relative imports; Rust modules and
// crates, submodules included), so a grep q cannot answer exactly still has a full code-graph
// answer and is blocked. Other source (Python, Go, C-family: definitions only; WGSL, GLSL, TOML:
// not at all) has no full answer there, so such greps are allowed (KIT-T085, KIT-T424, KIT-T1630).
const IMPORT_GRAPH_EXTS = new Set(['.js', '.mjs', '.cjs', '.ts', '.mts', '.cts', '.jsx', '.tsx', '.vue', '.svelte', '.rs']);
const RG_TYPE_EXT = { python: 'py', bash: 'sh', rust: 'rs' };
const DEFINITION_LANGS = FAMILIES.map((f) => f.name).join(', ');
// Detects --include=*.rs / --include=*.wgsl / -g '*.rs' style glob flags, or a path/dir
// argument that ends in a non-indexed extension or a dir segment that implies one
// (e.g. `src/shaders/` cannot signal ext, but `**/*.rs` can). Also matches `rg -t rust`.
// Strategy: extract every argument token; if ALL extension hints found are non-indexed
// (i.e. no indexed extension appears in the token set), allow the grep. When there is NO
// extension signal at all, keep the current behaviour (block) — unknown → conservative.
// Workflow DATA, not source (KIT-T167): a `.ai` store or the central claude-kit-data projects
// tree. Inventorying those is exactly what the .ai contract asks for at session start, and
// code-graph indexes none of it — so `source-discovery` must never claim them. RULE 1
// (store-grep) stays the arbiter for those paths and points at `q`.
const WORKFLOW_DATA = /(?:^|[\\/\s"'=])(?:\.ai|claude-kit-data)(?:[\\/]|$)/i;
function targetsWorkflowData(c) {
  return c.split(/\s+/)
    .map((t) => t.replace(/^["']|["']$/g, ''))
    .some((t) => t && !t.startsWith('-') && WORKFLOW_DATA.test(t));
}

function targetsOnlyNonIndexedExtensions(c) {
  // Collect extension hints from --include / -g / -e flags and from path-ish tokens.
  const exts = new Set();
  // --include=*.rs  --include *.wgsl  -g '*.rs'  globs in the command
  for (const m of c.matchAll(/(?:--include|--glob|-g)\s*[=\s]?["']?\*(\.[A-Za-z0-9]+)["']?/gi)) {
    exts.add(m[1].toLowerCase());
  }
  // rg --type / -t <langname>  (e.g. `rg -t rust foo`)
  for (const m of c.matchAll(/(?:-t|--type)\s+([A-Za-z0-9]+)/gi)) {
    const lang = m[1].toLowerCase();
    // Map known rg type-names that are non-indexed source langs.
    if (['rust', 'wgsl', 'glsl', 'hlsl', 'py', 'python', 'c', 'cpp', 'go', 'java', 'kotlin', 'swift', 'ruby', 'sh', 'bash', 'fish', 'toml', 'yaml'].includes(lang)) {
      exts.add('.' + (RG_TYPE_EXT[lang] || lang));
    }
    if (['js', 'javascript', 'ts', 'typescript'].includes(lang)) exts.add('.js');
  }
  // Path tokens like `**/*.rs` or `src/*.wgsl`
  for (const m of c.matchAll(/\*(\.[A-Za-z0-9]+)\b/gi)) {
    exts.add(m[1].toLowerCase());
  }
  // A path argument ending in a source extension (e.g. `grep foo crates/` has no ext hint,
  // but `grep -r foo crates/*.rs` does via the glob above; plain dir paths give no signal).
  if (exts.size === 0) return false; // no signal — keep current behaviour (block)
  const hasIndexed = [...exts].some((e) => IMPORT_GRAPH_EXTS.has(e));
  return !hasIndexed; // ALL hints are non-indexed → allow
}

let repoRoot = '';
let segmentCwd = process.cwd(); // where the judged segment runs: the hook's cwd, or the directory an earlier `cd` of the command chose
let wholeCommand = ''; // every segment of the call: a block names the segment that wrote the file it searches (KIT-T1439)
let grepInput = null; // the Grep tool's own fields: its pattern is read from here, never parsed back out of the rendered `rg` line
const callOf = (c) => (grepInput ? classifyCalls('Grep', grepInput) : classifyCalls('Bash', { command: c }))[0];
main().catch((e) => {
  checkFault('query-gate', 'search-shape', e);
  process.exit(0);
});

async function main() {
  const p = await payload();
  const input = p.tool_input || {};
  grepInput = p.tool_name === 'Grep' ? input : null;
  const cmd = (grepInput ? grepToolCommand(input) : input.command || '').trim();
  if (!cmd) process.exit(0);
  wholeCommand = cmd;
  const root = gitRoot();
  if (!adopted(root)) process.exit(0); // opt-in: only KIT-adopted repos
  repoRoot = root;

  // Judge EVERY segment, not just the leader (KIT-T056 — `true || grep .ai/` escaped).
  // A segment after a single `|` receives the previous command's OUTPUT, so a search
  // tool there with no path-ish args is filtering text (allowed); `||`/`&&`/`;` chains
  // run against the FILESYSTEM and are judged in full.
  const parts = segments(cmd, { shell: shellOfTool(p.tool_name) });
  if (parts.ambiguous && leadsSearch(parts.text)) {
    const { reason, at, span } = parts.ambiguity;
    process.stderr.write(`\nBLOCKED: a search command cannot be judged (retrieval gate). ${AMBIGUOUS_MESSAGE}\n  Ambiguous span: ${reason} at character ${at}, near "${span}".\n  A single-quoted pattern is never ambiguous in either shell: grep -E 'test result|"quoted"|FAILED'.\n${excludeFooter('source-discovery')}`);
    process.exit(2);
  }
  const laundered = parts.ambiguous ? null : pipedTreeSearch(parts);
  if (laundered && !excludedByConfig(root, 'source-discovery', laundered.search)) {
    logSearch(root, { event: 'blocked', rule: 'source-discovery', ...(callOf(laundered.search) || {}) });
    process.stderr.write(pipedTreeMsg({ ...laundered, exact: exactLine(laundered.search, 'code'), q: Q }) + excludeFooter('source-discovery'));
    process.exit(2);
  }
  let feedsFromItem = ''; // the item file the previous segment read, so a piped search filters it
  let fedPath = ''; // the one source file the previous segment read, so a piped grep searches it
  const loops = []; // the open shell loops whose variable ranges over files (lib/loop-search.mjs)
  let previous = ''; // the text of the previous segment
  const resolved = parts.ambiguous ? new Map() : resolvedSegments(parts, shellOfTool(p.tool_name));
  for (const [at, seg] of [...parts].entries()) {
    const { text, after } = seg;
    // A loop or conditional body (`do tail -n 1 f`, `then head f`) is judged from its command word (KIT-T1647).
    const c = fromCommandWord((resolved.get(seg) ?? text).trim()).trim();
    if (!c) continue;
    const base = storeBaseOf(cmd, at, p.tool_name);
    segmentCwd = cwdBefore(cmd, at, p.tool_name);
    const piped = after === '|';
    const opened = loopFileVariable(c, piped ? previous : '');
    previous = c;
    if (opened) loops.push(opened);
    else if (c === 'done') loops.pop();
    const verdict = (piped && feedsFromItem && leadsSearch(c)) ? { id: 'store-grep', msg: storeMsg(c, feedsFromItem) } : (piped && fedPath && (fedSearchVerdict(c, fedPath) || fedReadVerdict(c, fedPath))) || judge(c, piped, base, loops);
    feedsFromItem = readsItemFile(c);
    fedPath = readsSourceFile(c);
    if (verdict) {
      // KIT-T051 exclusion: a path glob under the verdict's check-id in
      // .claude-kit-ignore.yaml lets a command through (e.g. allow grepping a generated
      // tree). Match any path-ish token in the command against that id. Fail-open.
      if (excludedByConfig(root, verdict.id, c)) continue;
      logSearch(root, { event: 'blocked', rule: verdict.id, ...(callOf(c) || {}) });
      process.stderr.write(verdict.msg + excludeFooter(verdict.id));
      process.exit(2);
    }
  }
  process.exit(0);
}

// The item file a segment names, or ''. A segment feeds a piped search only when it names an item FILE; a sed script such as /Notes/,/History/p is not one.
function readsItemFile(c) {
  const tok = shellTokens(c);
  const tool = (tok[0] || '').replace(/.*[\\/]/, '').toLowerCase();
  return (READ.test(tool) || tool === 'sed') ? fileOperands(tool, tok.slice(1)).find((a) => STORE.test(a) && isItemPath(a)) || '' : '';
}

const toolOf = (tok) => awkTool((tok[0] || '').replace(/.*[\\/]/, '').toLowerCase());
// A segment's words with its redirections out, so `grep -c x f.log 2>/dev/null` names one file (KIT-T1638).
const commandTokens = (c) => withoutRedirects(shellTokens(beforeOuterCloser(c)));

// The one named non-store file a cat/head/tail/sed-range segment reads, or ''.
function readsSourceFile(c) {
  const tok = commandTokens(c);
  const file = fedFile(toolOf(tok), tok.slice(1));
  return file && !STORE.test(file) ? file : '';
}

// The directory segment `at` runs in.
function cwdBefore(command, at, toolName) {
  if (!CD_WORD.test(command)) return process.cwd();
  try {
    return commandCwd(command, process.cwd(), { upto: at, shell: shellOfTool(toolName) });
  } catch {
    return process.cwd();
  }
}

// The block for a search a one-file search names or a pipe feeds `file`; null when its files are exempt (scratch, outside every repo).
// After a `cd` the files are resolved against the directory it chose, so the printed q line holds a path that works from anywhere.
function oneFileVerdict(c, found, message = oneFileMsg) {
  const where = { root: repoRoot, cwd: segmentCwd };
  const files = segmentCwd === process.cwd() ? found.files : found.files.map((f) => resolve(segmentCwd, f).replace(/\\/g, '/'));
  if (grepInput || exemptFiles(files, where)) return null;
  const pattern = found.pattern ?? (callOf(c) || {}).pattern ?? null;
  return { id: 'one-file-search', msg: message({ ...found, files, pattern, command: c, chain: wholeCommand, named: found.files, q: Q, ...where }) + unresolvedTargetNote(files) };
}

function fedSearchVerdict(c, file) {
  const tok = commandTokens(c);
  const found = fedSearch(toolOf(tok), tok.slice(1), file);
  return found && oneFileVerdict(c, found);
}

// `cat f | head -40`: a line read of the file the previous segment fed, the Read tool's (KIT-T1657).
function fedReadVerdict(c, file) {
  const tok = commandTokens(c);
  const found = fedRead(toolOf(tok), tok.slice(1), file);
  return found && oneFileVerdict(c, found, readFileMsg);
}

// True iff any path-ish argument in the command is excluded from `id` by a config glob.
function excludedByConfig(root, id, c) {
  try {
    const toks = c.split(/\s+/).filter((t) => t && !t.startsWith('-') && /[\\/.]/.test(t));
    return toks.some((t) => pathExcluded(root, id, t.replace(/^["']|["']$/g, '')));
  } catch {
    return false;
  }
}

const CD_WORD = /(?:^|[\s;&|(])(?:cd|pushd|set-location|sl)\b/i;

// The repo-relative `.ai/...` directory a `cd` earlier in the command put segment `at` in, or '' (relative operands there are store paths).
function storeBaseOf(command, at, toolName) {
  if (!CD_WORD.test(command)) return '';
  try {
    const cwd = commandCwd(command, process.cwd(), { upto: at, shell: shellOfTool(toolName) });
    const rel = relative(realpathSync.native(repoRoot), realpathSync.native(cwd)).replace(/\\/g, '/');
    return rel === '.ai' || rel.startsWith('.ai/') ? rel : '';
  } catch {
    return '';
  }
}

const GLOB_VALUE_FLAG = /^(?:--glob|--iglob|--include|-g)$/;

// The values of a search's glob options (`--glob '.ai/tickets/*.md'`, `--include=*.md`): they scope the search like a path does.
function globValues(argv) {
  return argv.flatMap((a, i) => {
    const inline = /^(?:--glob|--iglob|--include)=(.*)$/.exec(a);
    if (inline) return [inline[1].replace(/^["']|["']$/g, '')];
    return GLOB_VALUE_FLAG.test(a) && argv[i + 1] ? [argv[i + 1].replace(/^["']|["']$/g, '')] : [];
  });
}

// Return a block message, or null to allow. One simple command (no pipe/chain).
// `piped` = this segment reads the previous command's stdout. `base` = the `.ai/...` directory the segment runs in, or ''.
function judge(c, piped = false, base = '', loops = []) {
  let tok = commandTokens(c);
  while (tok.length && (ENV_ASSIGNMENT.test(tok[0]) || tok[0] === 'env')) tok = tok.slice(1);
  if (!tok.length) return null;
  let tool = toolOf(tok); // basename, lower; gawk/mawk/nawk judged as awk
  // xargs feeds stdin as FILENAMES to its command — that command reads files, so
  // unwrap and judge IT, un-piped (`find ... | xargs grep x` is discovery, not a filter).
  if (tool === 'xargs') {
    tok = tok.slice(1);
    while (tok.length && tok[0].startsWith('-')) tok.shift();
    if (!tok.length) return null;
    tool = toolOf(tok);
    c = tok.join(' ');
    piped = false;
  }
  const git = tool === 'git' ? gitCommand(tok.slice(1)) : null;
  const gitGrep = git !== null && git.sub === 'grep';
  const argv = gitGrep ? git.args : tok.slice(1); // the tokens after the tool word, after `git grep` for a git grep
  const isSearch = SEARCH.test(tool) || gitGrep;
  const isRead = READ.test(tool);
  const isFind = tool === 'find' || tool === 'get-childitem' || tool === 'gci';
  // A search naming a loop variable that ranges over files searches the whole set, one grep per file (KIT-T1723).
  const looped = isSearch ? loopedSearch(tool, argv, loops) : null;
  if (looped) return STORE.test(looped.list) ? { id: 'store-grep', msg: storeMsg(c) } : { id: 'source-discovery', msg: loopSearchMsg({ command: c, loop: looped, pattern: (callOf(c) || {}).pattern, q: Q }) };
  // A piped search/read with no FILE argument is filtering the previous command's
  // OUTPUT — the explicitly-allowed case. Patterns must not count as paths: quoted
  // spans are stripped (regexes carry \d, alternation /) and the first bare positional
  // of a search tool is its pattern. (find/gci never filter stdin — no exemption.)
  if (piped && (isSearch || isRead)) {
    const unquoted = c.replace(/"[^"]*"|'[^']*'/g, ' ');
    const words = unquoted.split(/\s+/).filter(Boolean).slice(1);
    const positionals = (gitGrep ? gitCommand(words).args : words).filter((a) => !a.startsWith('-'));
    const fileArgs = isRead ? positionals : positionals.slice(1);
    if (!fileArgs.some((a) => /[\\/]/.test(a))) return null;
  }

  // RULE 1 — the work store is `q`'s to SEARCH. A text tool doing DISCOVERY over it (recursive /
  // dir / glob / multi-file / find) routes to q, which sees the links+history a grep is blind to.
  // Coverage-scoped (KIT-T272): `q` does NOT expose a file's raw shape, the next id, or a directory
  // listing — so reading/grepping ONE specific named store file (item OR config: the maintainer's
  // "you know exactly where + what" case, KIT-T080) is correct via the Read/Grep tools and must pass,
  // and a heredoc/redirect WRITE whose body merely names a store path is not a store read at all
  // (the memory-file false positive, inbox 2026-08-31-0346).
  const isStoreWrite = isRead && /(?:>>?|<<)/.test(c.replace(/'[^']*'|"[^"]*"/g, ' '));
  const searched = isSearch && tool !== 'select-string' && tool !== 'sls';
  const operands = searched ? searchPaths(argv, { git: gitGrep }) : [];
  const inBase = (a) => (base && !/^(?:[A-Za-z]:)?[\\/]/.test(a) ? `${base}/${a}` : a);
  const naming = searched ? [...operands.map(inBase), ...globValues(argv), ...(base && !operands.length ? [`${base}/`] : [])].join(' ') : c;
  if ((isSearch || isRead || isFind) && STORE.test(naming) && !isStoreWrite) {
    // A search tool's first positional is its pattern, not a path; flag VALUES (`head -n 50`) aren't
    // FILEISH — so count the concrete store FILES among the args, not bare positionals.
    const positionals = (base ? fileOperands(tool, argv) : argv.filter((a) => !a.startsWith('-')).map((a) => a.replace(/^["']|["']$/g, ''))).map(inBase);
    const storeFiles = positionals.filter((a) => STORE.test(a) && FILEISH.test(a) && !/(?:^|[\\/])\.ai[\\/]?$/.test(a));
    // ONE specific named file (no find, no recursion) — read/grep it directly; q can't return its raw
    // form. Discovery (find, recursion, a store dir, a glob, or >1 concrete file) stays q's to answer.
    const oneNamedFile = !isFind && !RECURSIVE_FLAG.test(c) && storeFiles.length === 1 && !hasGlob(storeFiles[0]);
    // A pattern search of an ITEM file is q's whatever the file count (KIT-T871, KIT-D134); a plain read passes.
    const itemFile = positionals.find((a) => STORE.test(a) && isItemPath(a));
    const searchesItem = itemFile && isPatternSearch(tool, argv, gitGrep);
    if (!oneNamedFile || searchesItem) return { id: 'store-grep', msg: storeMsg(c, itemFile) };
  }

  // RULE 2 — discovery search of the source tree belongs to the code graph.
  // EXCEPTION (KIT-T085): a grep the code index cannot answer exactly, explicitly scoped to
  // source outside code-graph's module graph (anything but JS/TS), is allowed: code-graph has
  // definitions at most for it, so blocking strands the agent. With NO extension signal (no
  // --include / glob / -t flag) keep blocking — unknown scope routes to code-graph.
  if (isSearch) {
    const args = argv.filter((a) => !a.startsWith('-'));
    // PowerShell parameters are whole -Names (`-Path`, `-Pattern`), not bundled short flags, so RECURSIVE_FLAG would
    // read `-Pattern` as `-r`. Select-String is tree-wide only with -Recurse, a wildcard or a directory path.
    const psSearch = tool === 'select-string' || tool === 'sls';
    // Targeted = every path operand is a concrete file, or a scratch dir: one file never launders a directory beside it (KIT-T1069).
    const paths = searchPaths(argv, { git: gitGrep });
    const targetsOneFile = (psSearch ? args.some((a) => FILEISH.test(a)) : targetsOnlyFiles(paths)) || targetsOnlyScratch(psSearch ? args : paths) || targetsOutsideRepos(paths, repoRoot, process.cwd());
    const psTreeWide = /s-recurse/i.test(c) || args.some((a) => /[*?]|[\/]$/.test(a));
    const recursive = psSearch ? psTreeWide : RECURSIVE_FLAG.test(c) || tool === 'rg' || tool === 'ag' || tool === 'ack' || gitGrep || paths.some(hasGlob);
    const dependency = recursive && registryTarget(c); // a crate dir looks like a file (`rapier3d-0.25.1`), so judge it first
    if (dependency) return { id: 'registry-grep', msg: registryMsg(c, dependency) };
    if (recursive && !targetsOneFile) {
      if (targetsWorkflowData(c)) return null;             // workflow data — RULE 1's business
      // The code index answers a language-scoped grep exactly (KIT-T101): redirect those and keep
      // allowing the shapes it cannot answer (unmodelled flags, foreign regex dialects).
      const eq = indexEquivalent(c, { qPath: Q, root: repoRoot, cwd: segmentCwd });
      const unresolved = unresolvedTargetNote(paths);
      const revised = gitGrep ? revisionMsg({ command: c, call: callOf(c), args: argv, q: Q, cwd: segmentCwd }) : '';
      if (revised) return { id: 'source-discovery', msg: revised };
      if (eq) return { id: 'source-discovery', msg: indexMsg(c, eq) + unresolved };
      // No exact index answer: allow, unless the target is a directory q code --dir scans whole (KIT-T1667).
      if (!unindexedDir(paths) && targetsOnlyNonIndexedExtensions(c)) return null;
      return { id: 'source-discovery', msg: graphMsg(c, paths) + unresolved };
    }
  }
  // RULE 3 — a pattern search of ONE named file is q code --dir <file>'s (KIT-D134, KIT-T1342); reading it is Read's.
  // Store files stay RULE 1's business (item files go to q show, config/state files read directly).
  if (isSearch && !STORE.test(naming)) {
    const found = oneFileSearch(tool, argv, { git: gitGrep });
    const block = found && oneFileVerdict(c, found);
    const revised = block && gitGrep ? revisionMsg({ command: c, call: callOf(c), args: argv, q: Q, cwd: segmentCwd }) : '';
    if (block) return revised ? { id: block.id, msg: revised } : block;
  }
  // RULE 4 — a line-range read of ONE named file (head, tail, sed -n, awk 'NR==n') is the Read tool's (KIT-T1551, KIT-T1600); a read of piped output passed above.
  if ((isRead || tool === 'sed' || tool === 'awk') && !STORE.test(naming)) {
    const found = readsOneFile(tool, argv);
    const block = found && oneFileVerdict(c, found, readFileMsg);
    if (block) return block;
  }
  // A `find … -name/-path` is a FILENAME lookup — OUTSIDE code-graph's coverage entirely (it answers
  // symbols/imports/surface, never "which files are named X"). Redirecting it to code-graph was always
  // a dead end (asset/data dirs, non-JS/TS, and every filename query alike — KIT-T272). The tool that
  // covers filename patterns is Glob; the agent may use it or `find` freely. `find` over the .ai store
  // stays RULE 1's business (q enumerates items). So the gate no longer blocks source `find`.

  return null;
}

const MAX_SCOPE_PATHS = 4;

// The grep's concrete path operands as `--path <repo-relative>` flags; a glob or a path outside the repo is left out.
function scopeFlags(paths) {
  const [root, cwd] = [repoRoot, process.cwd()].map((p) => realpathSync.native(p));
  const rels = paths.filter((p) => p && !hasGlob(p)).map((p) => relative(root, resolve(cwd, p)).replace(/\\/g, '/'))
    .filter((r) => r && !r.startsWith('..') && !isAbsolute(r));
  return rels.slice(0, MAX_SCOPE_PATHS).map((r) => ` --path ${r}`).join('');
}

// A directory the index does not cover: gitignored build output (target/) or another checkout. q scans it with --dir (KIT-T1650).
function unindexedDir(paths) {
  const [root, cwd] = [repoRoot, process.cwd()].map((p) => realpathSync.native(p));
  const outputOf = buildOutputJudge(root);
  return paths.find((p) => {
    if (!p || hasGlob(p)) return false;
    const rel = relative(root, resolve(cwd, p));
    return rel.startsWith('..') || isAbsolute(rel) || outputOf(rel);
  }) || null;
}

// The exact q command for the blocked search: its pattern, scope and regex flag, ready to run.
function exactLine(c, verb, paths = []) {
  const call = callOf(c);
  const pattern = call && call.pattern;
  if (!pattern) return [];
  const quoted = /^[\w.-]+$/.test(pattern) ? pattern : `'${pattern.replace(/'/g, `'\\''`)}'`;
  const terms = pattern.split(/\\?\|/);
  if (verb === 'fts' && terms.length > 1 && terms.every((t) => /^[\w.-]+$/.test(t))) return [`Exact equivalent:  node "${Q}" fts ${terms.join(' ')} --any`, ''];
  if (verb !== 'code') return [`Exact equivalent:  node "${Q}" ${verb} ${quoted}`, ''];
  const dir = unindexedDir(paths);
  if (dir) return [`Exact equivalent:  node "${Q}" code ${quoted}${call.shape === 'regex' ? ' --regex' : ''} --dir ${quoteArg(dir)}   (a log, build-output or other-checkout directory: q scans it on demand)`, ''];
  const scope = scopeFlags(paths);
  return [`Exact equivalent:  node "${Q}" code ${quoted}${call.shape === 'regex' ? ' --regex' : ''}${scope}${scope ? '' : '   (add --lang L --path P as needed)'}`, ''];
}

const exactCommand = (lines) => (lines[0] || '').replace(/^Exact equivalent:\s+/, '');

function storeMsg(c, itemPath) {
  const show = itemPath && itemEquivalent(itemPath, Q);
  return [
    '',
    'BLOCKED: searching the .ai work store with a text tool.',
    `  ${trunc(c)}`,
    '',
    useStore(show, exactCommand(exactLine(c, 'fts')), Q),
    '',
    ...(show ? [`Exact equivalent:  ${show}`, ''] : exactLine(c, 'fts')),
    'Query the work graph instead — it knows the links/history a grep is blind to:',
    `  node "${Q}" governing <path>     # OPEN tickets/decisions governing a file`,
    `  node "${Q}" trail <id>           # walk UP an id to its governing decisions/origin`,
    `  node "${Q}" show <id> [<id> ...] # items, whole, by id (several ids: one call, no loop)`,
    `  node "${Q}" fts <terms...>       # full-text search title+body across stores`,
    `  node "${Q}" open [scope]         # open items (todo|doing|review)`,
    `  node "${Q}" show <id> > <scratch file>   # a long item: write it out, then Read the file or scan it with node`,
    `  node "${Q}" inbox [scope]        # untriaged captures, with age + file path`,
    `  node "${Q}" confirmations        # captures aged past the confirmation threshold`,
    `  node "${Q}" doc-trail <id>       # an item's history, newest first`,
    `  node "${Q}" --help               # the full query surface`,
    '',
    'This gate is the enforcement, not memory. (Read the q output, not the files.)',
    'If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it. Never',
    'silently fall back to grep (KIT-T236).',
    'For ONE specific config/state file (e.g. config.yml, SESSION.md), or one item file read whole, use the',
    'Read tool — q does not index config/state. A glob or a pattern search is q\'s, never a text tool.',
    '',
  ].join('\n');
}

function registryMsg(c, { spec }) {
  const call = callOf(c);
  return [
    '',
    'BLOCKED: grepping dependency sources (cargo registry / vendor dir) — q searches one crate directly.',
    `  ${trunc(c)}`,
    ...grepToolLines(Boolean(grepInput)),
    '',
    'Same hits, ranked and compact, with absolute paths (--limit 0 for all):',
    `  ${registryLine(spec, call && call.pattern, Q)}`,
    '',
    spec ? 'Add --lang rust --regex -i -w -C 2 as needed; q sym <name> --registry … lists definitions.'
      : 'Name the crate: --registry <crate-version> (rapier3d-0.25.1), or a bare <crate> when Cargo.lock pins one version.',
    grepInput ? targetedLookLines(true)[0] : 'A targeted look at ONE file: the Read tool, or `q code <text> --dir <file>` (a Bash grep of it is blocked too).',
    'If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it (KIT-T236).',
    '',
  ].join('\n');
}

function indexMsg(c, eq) {
  return [
    '',
    'BLOCKED: grepping the source tree — the code index answers this exactly.',
    `  ${trunc(c)}`,
    '',
    useTree(eq.q, Q),
    ...grepToolLines(Boolean(grepInput)),
    '',
    'Same hits, ranked and compact (definitions first, 40 lines by default; --limit 0 for all):',
    `  ${eq.q}`,
    '',
    'Other index queries:',
    `  node "${Q}" sym <name> [--type fn,struct,impl,use,mod]   definitions / impls / uses / mod tree`,
    `  node "${Q}" file <substring|glob>                        find files by path`,
    `  node "${Q}" code <text> --kind ticket|doc|config         tickets, docs and configs, same surface`,
    '',
    grepInput ? targetedLookLines(true)[0] : 'A targeted look at ONE file: the Read tool, or `q code <text> --dir <file>` (a Bash grep of it is blocked too).',
    `Logs, build output, gitignored or sibling-checkout files: node "${Q}" code <text> --dir <path> [-c|-l] (any directory or file).`,
    'If q ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it (KIT-T236).',
    '',
  ].join('\n');
}

function graphMsg(c, paths = []) {
  return [
    '',
    'BLOCKED: grepping the source tree to discover code.',
    `  ${trunc(c)}`,
    '',
    useTree(exactCommand(exactLine(c, 'code', paths)), Q),
    ...grepToolLines(Boolean(grepInput)),
    '',
    ...exactLine(c, 'code', paths),
    'Query the code graph FIRST — it resolves imports/symbols/surface without opening files:',
    `  node "${GRAPH}" --query importers-of <path>       # who imports X`,
    `  node "${GRAPH}" --query defines <symbol>           # where Y is defined`,
    `  node "${GRAPH}" --query surface <path>             # a module's public surface`,
    `  node "${GRAPH}" --query duplicate-defines <symbol> # TWINS of Y — flags the superseded one`,
    `  node "${GRAPH}" --query entry-points               # app roots (multi-root = two apps)`,
    '',
    'If code-graph ERRORS or answers wrongly: HARD STOP — `cap bug <what failed>`, then fix it.',
    'Falling back to grep instead of filing the failure is how the tool stays broken (KIT-T236).',
    'A non-zero exit with NOT-INDEXED / PATH-NOT-INDEXED means code-graph does not cover this repo/path',
    '(NOT "no match") — grep is then the correct tool, no bug to file (KIT-T272).',
    '',
    'Module-identity / "X isn\'t showing / which file?" → PROVENANCE FIRST, not runtime theories:',
    '  git log -- <path>   +   duplicate-defines / entry-points above   (KIT-T079).',
    '',
    ...targetedLookLines(Boolean(grepInput)),
    '',
    `NOTE: code-graph indexes definitions (defines / surface / duplicate-defines) for ${DEFINITION_LANGS};`,
    'import edges (importers-of) resolve for JS/TS relative imports and Rust modules and crates, framework',
    'submodules included. A grep scoped to other source (--include=*.py, --include=*.wgsl, -t go, etc.)',
    'that q code cannot answer exactly is ALLOWED (KIT-T085).',
    '',
  ].join('\n');
}

const trunc = (s) => (s.length > 120 ? s.slice(0, 117) + '...' : s);

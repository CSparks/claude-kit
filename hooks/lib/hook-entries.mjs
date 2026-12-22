// hook-entries.mjs — the kit's hook entry points and whether a shell command runs one (KIT-T1357).
// A hook trusts its stdin as the harness's payload, so an agent that pipes a made-up payload into one (a TaskStop into
// agent-roster.mjs releases another agent's claims) acts with the harness's authority. Only the harness runs hooks.
//
//   SCRIPT_IN_COMMAND                      -> the hook script a hooks.json command launches through compat-run.mjs
//   hookEntryNames(hooksJsonPath?)         -> Set of file names: every script hooks.json launches, plus the launchers
//   runsHookEntry(command, toolName, names?) -> true when a segment runs one: node/bun/deno whose script (first non-flag
//        argument), `-e` code or `--import` module names an entry (a pipe into it too), an entry run as the command, or
//        a quoted body (`bash -c`, `eval`, `builds --run`) that does either. A test file (`agent-roster.test.mjs`), a node
//        script given an entry's path as an argument, a git or read command, and a lone print command pass, and so does
//        exactly `node --check <one .mjs path>` (a parse, no run; no other word, flag, redirect or chained command).
//        The quoted text of a kit verb (`t notes`, `cap`) whose output goes nowhere or only to readers is prose, not a run.
//        A command substitution (`$(...)`, a backtick pair), bare or inside double quotes, is judged as its own line.
//        A node or python heredoc script that splitHeredocs proves inert, or an inert node script a cat or tee heredoc writes to a
//        .js/.mjs file, is cut before the line is read, unless its body spawns or imports an entry; any other heredoc leaves the
//        line unreadable, which is refused (KIT-T2103).
//   spawnsHookEntry(command, toolName, { cwd?, names? }) -> the script path when a line runs a non-test script whose
//        source spawns an entry (a scratch probe that feeds a hook a payload), else null

import { readFileSync, statSync } from 'node:fs';
import { isAbsolute, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { segments, shellOfTool, shellTokens, unquoteSpans } from './shell-segments.mjs';
import { printsOnly } from './claims-release-match.mjs';
import { blankSpans, kitProseSpans } from './inert-spans.mjs';
import { substitutions } from './shell-substitutions.mjs';
import { splitHeredocs } from './heredoc-split.mjs';
import { provenInert } from './inert-code-body.mjs';
import { SHELL_CAPABLE } from './shell-capable-code.mjs';

export const SCRIPT_IN_COMMAND = /compat-run\.mjs"?\s+([a-z0-9-]+\.mjs)/;
const LAUNCHERS = ['compat-run.mjs', 'compat-core.mjs'];
const HOOKS_JSON = fileURLToPath(new URL('../hooks.json', import.meta.url));
const RUNTIMES = new Set(['node', 'bun', 'deno']);
const HOOKS_PATH = /(?:^|\/)hooks\/([a-z0-9-]+\.mjs)/g;
const QUOTE_MARKS = /["'`^]/g;
const COMMAND_EXTENSION = /\.(?:exe|cmd)$/i;
const CODE_FLAGS = new Set(['-e', '--eval', '-p', '--print']);
const MODULE_FLAGS = new Set(['-r', '--require', '--import', '--loader']);
const PARSE_ONLY_ARITY = 3;
const NODE_WORD = /^node(?:\.exe)?$/i;
const CHECK_FLAG = '--check';
const PLAIN_MJS_PATH = /^[\w./\\:-]+\.mjs$/;
const SCRIPT_FILE = /\.[cm]?js$/i;
const TEST_FILE = /\.test\.[cm]?js$/i;
const SPAWNS = /\b(?:spawnSync|spawn|execFileSync|execFile|execSync|fork)\s*\(|test-harness(?:\.mjs)?['"]/;
const SCRATCH_PATH = /(?:^|[\\/])(?:target|scratchpad|tmp|temp)[\\/]/i;
const HOOKS_FOLDER = /\bhooks\b/i;
const SCRIPT_READ_MAX_BYTES = 1 << 20;
const SUBSTITUTED = 'output';

export function hookEntryNames(hooksJsonPath = HOOKS_JSON) {
  const names = new Set(LAUNCHERS);
  let wiring = {};
  try { wiring = JSON.parse(readFileSync(hooksJsonPath, 'utf8')).hooks || {}; } catch { return names; }
  for (const groups of Object.values(wiring)) {
    for (const group of groups || []) {
      for (const hook of group.hooks || []) {
        const script = SCRIPT_IN_COMMAND.exec(hook.command || '')?.[1];
        if (script) names.add(script);
      }
    }
  }
  return names;
}

// Both readings of a backslash: a Windows path separator, and a shell escape that vanishes (`agent-r\oster.mjs`).
const readings = (token) => {
  const word = unquoteSpans(String(token || '')).replace(QUOTE_MARKS, '');
  return [word.replace(/\\/g, '/'), word.replace(/\\/g, '')];
};
const baseNames = (token) => readings(token).map((v) => (v.split('/').pop() || '').replace(COMMAND_EXTENSION, '').toLowerCase());
// An entry is a bare name (run from inside hooks/) or a path whose folder is hooks/: scripts/code-graph.mjs is a CLI that
// shares a hook's file name.
const named = (token, names) => readings(token).some((v) => {
  const parts = v.toLowerCase().split('/');
  return names.has(parts[parts.length - 1]) && (parts.length === 1 || parts[parts.length - 2] === 'hooks');
});
const codeNames = (token, names) => readings(token).some((v) => [...v.toLowerCase().matchAll(HOOKS_PATH)].some((m) => names.has(m[1])));

// The script a runtime word runs: its first non-flag argument, or the module or code a flag hands it.
function runtimeRuns(tokens, at, names) {
  for (let j = at + 1; j < tokens.length; j++) {
    const arg = unquoteSpans(tokens[j]);
    if (CODE_FLAGS.has(arg)) return codeNames(tokens[j + 1], names);
    if (MODULE_FLAGS.has(arg)) { if (named(tokens[j + 1], names)) return true; j++; continue; }
    if (!arg.startsWith('-')) return named(tokens[j], names);
  }
  return false;
}

function runs(tokens, names, toolName) {
  if (named(tokens[0], names)) return true;
  if (tokens.some((t) => /\s/.test(unquoteSpans(t)) && commandRuns(unquoteSpans(t), toolName, names))) return true;
  return tokens.some((t, i) => baseNames(t).some((b) => RUNTIMES.has(b)) && runtimeRuns(tokens, i, names));
}

// `node --check <one .mjs path>` and nothing else: node parses the file and runs none of it (KIT-T1613).
function parseOnly(segs) {
  if (segs.length !== 1) return false;
  const tokens = shellTokens(segs[0].text);
  return tokens.length === PARSE_ONLY_ARITY && NODE_WORD.test(tokens[0]) && tokens[1] === CHECK_FLAG && PLAIN_MJS_PATH.test(unquoteSpans(tokens[2]));
}

// A quoted body (`bash -c "..."`) is judged here, without the parse-only allowance.
function commandRuns(text, toolName, names, { allowParseOnly = false } = {}) {
  const segs = segments(text, { shell: shellOfTool(toolName) });
  if (segs.ambiguous) return runs(text.split(/\s+/), names, toolName);
  if (printsOnly(segs) || (allowParseOnly && parseOnly(segs))) return false;
  return segs.some((s) => runs(shellTokens(s.text), names, toolName));
}

// The script files a line hands a runtime word to run (its first non-flag argument), test files left out.
function scriptsRun(text, toolName) {
  const segs = segments(text, { shell: shellOfTool(toolName) });
  if (segs.ambiguous) return [];
  return segs.flatMap((s) => {
    const tokens = shellTokens(s.text);
    const at = tokens.findIndex((t) => baseNames(t).some((b) => RUNTIMES.has(b)));
    if (at < 0) return [];
    const script = tokens.slice(at + 1).map((t) => unquoteSpans(t)).find((t) => !t.startsWith('-'));
    return script && SCRIPT_FILE.test(script) && !TEST_FILE.test(script) ? [script] : [];
  });
}

const entryLiteral = (source, names) => [...names].some((n) => new RegExp(`['"\`/\\\\]${n.replace('.', '\\.')}['"\`]`).test(source));

/**
 * The scratch script a line runs (`node target/probe.mjs`: a path through a target, scratchpad, tmp or temp folder) when
 * its own source spawns a kit hook entry point: it calls a process-spawning function or the test harness, names a hooks
 * folder and quotes an entry's file name. Kit scripts (`scripts/claims.mjs` spawns its own helpers) and test files are
 * never judged; a test file is where a hook is spawned against throwaway state. A file that cannot be read is not judged.
 */
export function spawnsHookEntry(command, toolName, { cwd = process.cwd(), names = hookEntryNames() } = {}) {
  return scriptsRun(String(command || ''), toolName).find((script) => {
    try {
      const path = isAbsolute(script) ? script : resolve(cwd, script);
      if (!SCRATCH_PATH.test(path) || statSync(path).size > SCRIPT_READ_MAX_BYTES) return false;
      const source = readFileSync(path, 'utf8');
      return SPAWNS.test(source) && HOOKS_FOLDER.test(source) && entryLiteral(source, names);
    } catch {
      return false;
    }
  }) || null;
}

// The line with each substitution inside double quotes cut to a plain word, once its body has been judged on its own.
const withoutQuotedRuns = (text, found) => found.filter((s) => s.quoted).reduceRight((t, s) => `${t.slice(0, s.start)}${SUBSTITUTED}${t.slice(s.end)}`, text);

const EXPANDING = /[$`]/;
const DATA_LEAD = /^(?:cat|tee)$/i;
const IMPORT_WORD = /\b(?:import|require)\b/;

// A heredoc body that names an entry the way a script reaches it (a spawn, the test harness, an import) or that is itself a command line running one.
const bodyRunsEntry = (body, toolName, names) => (HOOKS_FOLDER.test(body) && ((SPAWNS.test(body) && entryLiteral(body, names)) || (IMPORT_WORD.test(body) && [...body.matchAll(HOOKS_PATH)].some((m) => names.has(m[1])))))
  || commandRuns(body, toolName, names);

// A cat or tee heredoc that writes only script files (`cat > target/count.mjs <<'EOF'`) from a body proven inert as node code.
const writesInertScript = (h) => DATA_LEAD.test(h.lead) && h.targets.length > 0 && h.targets.every((t) => SCRIPT_FILE.test(t) && !TEST_FILE.test(t))
  && !SHELL_CAPABLE.test(h.body) && provenInert(h.body, 'node');

/**
 * The line with each plain heredoc cut out, its operator word with it: a script a node or python reads that splitHeredocs proved inert
 * (heredoc-split.mjs), with no `$` or backtick the shell would expand. `hooked` is true when any heredoc body of the line runs an
 * entry; every other heredoc, and a line the splitter cannot read exactly, stays whole and so stays unreadable (KIT-T2103).
 */
function withoutPlainHeredocs(command, toolName, names) {
  const split = splitHeredocs(command, { shell: shellOfTool(toolName) });
  if (!split) return { text: command, hooked: false };
  const hooked = split.heredocs.some((h) => bodyRunsEntry(h.body, toolName, names));
  const plain = split.heredocs.filter((h) => (h.cut || writesInertScript(h)) && (h.quoted || !EXPANDING.test(h.body)));
  const ranges = plain.flatMap((h) => [h.operator, h.span]).sort((a, b) => b[0] - a[0]);
  return { text: ranges.reduce((rest, [from, to]) => rest.slice(0, from) + rest.slice(to), command), hooked };
}

const PART_MAX = 40;
const OPEN_ENDED = 'a quote left open or a parenthesis that does not balance';

// The construct at `at` as the block quotes it: a parameter expansion to its brace, else the rest of its line.
const partAt = (text, at) => {
  const rest = text.slice(at, at + PART_MAX).split('\n')[0];
  return `\`${/^\$\{[^}]*\}/.exec(rest)?.[0] || rest}\``;
};

/**
 * The part that stopped the reader, for a line runsHookEntry refuses only because it cannot read it; null when the line
 * reads whole or plainly runs an entry. Words the block, never the verdict.
 */
export function unreadablePart(command, toolName, names = hookEntryNames()) {
  const heredocs = withoutPlainHeredocs(String(command || ''), toolName, names);
  if (heredocs.hooked || commandRuns(heredocs.text, toolName, names)) return null;
  const found = substitutions(heredocs.text, { shell: shellOfTool(toolName) });
  if (!found.unreadable) return null;
  return found.unreadableAt === -1 ? OPEN_ENDED : partAt(heredocs.text, found.unreadableAt);
}

export function runsHookEntry(command, toolName, names = hookEntryNames()) {
  const shell = shellOfTool(toolName);
  const heredocs = withoutPlainHeredocs(String(command || ''), toolName, names);
  if (heredocs.hooked) return true;
  const found = substitutions(heredocs.text, { shell });
  if (found.unreadable) return true;
  if (found.some((s) => runsHookEntry(s.body, toolName, names))) return true;
  const text = withoutQuotedRuns(heredocs.text, found);
  const prose = blankSpans(text, kitProseSpans(text, { shell }));
  return commandRuns(prose, toolName, names, { allowParseOnly: true });
}

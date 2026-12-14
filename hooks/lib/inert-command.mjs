// Can this shell call write a hand-authored source file at all? (hand-write-detect, KIT-T888, KIT-T1001)
// A call that cannot is never blamed for a source file that changed while it ran: another agent's Edit, a Codex
// patch or a broker landing in the same checkout is that writer's, not the call's.
//
//   isInertCommand(command, { root, shell }) -> true when every command the line runs is a generator, a reader, a kit
//     verb, a build or test runner, a shell keyword or an assignment, and no redirect aims at a source file inside `root`
//   leaderOf(text) -> the program a segment runs: its first word past leading assignments, path and .exe/.bat/.cmd dropped
//
// A published runtime script that writes only the kit store (kit-runtime-script.mjs, KIT-T1935) is a kit verb by its resolved path.
// A cp or mv whose every landing is no source path (a probe exe copied under target/, KIT-T1938) writes no source file.
// Anything else (an unknown program, a script, `node -e`, `bash`) stays attributable: the changed files then decide
// (KIT-D117). Command substitutions are classified as the commands they run; a quoting that cannot be trusted is
// judged piece by piece with every operator splitting (shell-segments.mjs blindSegments).

import { moveLinesCall } from './move-lines-call.mjs';
import { KIT_TOOL, redirectTargets } from './shell-write-scan.mjs';
import { blindSegments, segments, shellArgs } from './shell-segments.mjs';
import { nodeLoadedModules, nodeScriptName, nodeScriptPath, nodeTestFiles } from './node-args.mjs';
import { isKitRuntimeScript } from './kit-runtime-script.mjs';
import { copyTargets } from './shell-copy-target.mjs';
import { isSourcePath } from './shell-source-write.mjs';
import { landsOutsideRepo } from './lands-outside-repo.mjs';
import { commandCwd } from './shell-cwd.mjs';

const GENERATORS = /^(?:git|cargo|rustc|rustfmt|clippy-driver|npm|npx|pnpm|yarn|bun|make|cmake|ninja|dotnet|go|gofmt|prettier|eslint|black|ruff|isort|tsc|vite|esbuild|wasm-pack|gradle|gradlew|mvn|mvnw|bazel|adb|pytest|jest|vitest|mocha|cd|true|false|:)$/i;
// Commands that only read or print: with no redirect into a source file they cannot write one. sed is read-only without
// in-place editing and awk without a write construct (AWK_WRITES); both are judged below, not listed here.
const READERS = /^(?:cat|head|tail|less|more|wc|ls|stat|file|diff|cmp|grep|egrep|fgrep|rg|ag|ack|sort|uniq|cut|tr|echo|printf|pwd|date|sleep|which|whoami|tasklist|read|test|\[|\[\[|export|unset|local|declare)$/i;
const SED_IN_PLACE = /\s(?:--in-place\b|-[A-Za-z]*i)/;
const AWK = /^(?:awk|gawk|mawk|nawk)$/i;
// An awk program writes through a redirect or pipe on print, system(), a getline pipe, gawk's inplace, or a program file it loads.
const AWK_WRITES = /\bsystem\s*\(|\bprint(?:f)?\b[^;}\n]*[>|]|\|\s*getline\b|\bgetline\b[^;}\n]*<|\binplace\b|\s-f\b|--file\b|--source\b|\s-i\b/;
const CALL_OPERATOR = /^[&.]$/;
const TIMEOUT_WRAPPER = /^timeout$/i;
const DURATION = /^\d+(?:\.\d+)?[smhd]?$/;
// A program a cargo build left under target/<profile>/ (an example, a probe, a test exe): running it writes where its own
// code says, never a source file by design; a redirect into a source file is still judged on its own.
// A test exe lives in deps/ and an example in examples/ (`target/debug/deps/town_rules_census-<hash>.exe`).
const BUILT_EXE = /(?:^|[\\/])target[\\/](?:[\w.-]+[\\/])?(?:debug|release)[\\/](?:(?:deps|examples)[\\/])?[^\\/]+$/i;
// PowerShell cmdlets that only select, filter, format or print what flows through them, and the ones that move a location.
const PS_READERS = /^(?:Set-Location|Push-Location|Pop-Location|Select-Object|Select-String|Where-Object|Out-String|Out-Host|Measure-Object|Sort-Object|Format-Table|Format-List|Get-Content|Get-ChildItem|Get-Item|Test-Path|Write-Output|Write-Host|sls|gc|gci|sl|select|where|measure)$/i;
const PS_WRITES = /\b(?:Set-Content|Add-Content|Out-File|Tee-Object|Remove-Item|Copy-Item|Move-Item|New-Item|Rename-Item|Invoke-Expression|iex|WriteAll\w+|File\]::)|>/i;
const PURE_READERS =/^(?:nl|tac|rev|paste|comm|fold|column|basename|dirname|realpath|readlink|du|df|jq|sha1sum|sha256sum|md5sum|cksum|tree)$/i;
// Makes directories only: no file content is written (KIT-T1658, `mkdir -p target/logs && cargo test > target/logs/t.log`).
const DIRECTORY_MAKERS = /^mkdir$/i;
const BROKER_CLIENT = /^(?:submit|wait|watch|broker)\.mjs$/i;
// The build budget's readout (`builds`, `--status`, `--result`, `--wait`, `--broken`, `--audit`) only reads; `--run "<command>"`
// starts that command, which is judged as itself (KIT-T1678).
const BUILDS = /^builds$/i;
const BUILDS_RUN = '--run';
const ENV_ASSIGN = /^[A-Za-z_][A-Za-z0-9_]*=/;
const KEYWORD_ONLY = /^(?:for|select|case|in|esac|done|fi|function|\}|\))$/;
// A subshell or group opening before the command, alone or glued to it: `( cargo test`, `(cargo test`, `{ cargo test` (KIT-T1004).
const GROUP_OPEN = /^[({]+/;
const KEYWORD_THEN_COMMAND = /^(?:do|then|else|elif|if|while|until|time|!)$/;
const UNRESOLVED_TARGET = /[$`*?]/;
const NULL_DEVICE = /^\/dev\/null$/;
const SUBSTITUTION_OPEN = '$(';

const nameOf = (word) => String(word).replace(/.*[\\/]/, '').replace(/\.(?:exe|bat|cmd)$/i, '');

// The words of a segment past its leading assignments, operators, group openers and wrappers; `assigned` holds the assignments and
// the `.` and `&` call operators dropped (a leading `.` dot-sources a file, so it shapes the environment like a `source`).
const leadingParts = (text) => {
  const words = shellArgs(text);
  const assigned = [];
  for (;;) {
    if (words.length && (ENV_ASSIGN.test(words[0]) || CALL_OPERATOR.test(words[0]))) assigned.push(words.shift());
    else if (words.length && GROUP_OPEN.test(words[0])) dropGroupOpen(words);
    else if (words.length && KEYWORD_THEN_COMMAND.test(words[0])) words.shift();
    else if (words.length && TIMEOUT_WRAPPER.test(words[0])) dropTimeoutWrapper(words);
    else return { words, assigned };
  }
};

const leadingWords = (text) => leadingParts(text).words;

// A line that can shape the environment of the kit call it holds (node preloads code through NODE_OPTIONS, NODE_PATH and
// NODE_REPL_EXTERNAL_MODULE; PATH, BASH_ENV, LD_PRELOAD and a function or alias redirect what runs) never earns inertness from the
// call's name: any segment with a leading assignment or one of the variable-and-definition builtins, a printf -v, a function
// definition, NODE_ anywhere once quotes and backslashes are gone, or a hook NODE_OPTIONS that preloads a module. Arguments of
// those builtins are not read: every form of naming a variable (brace, expansion, attached -v) is covered by the builtin itself.
const SHELL_QUOTING = /["'`\\]/g;
const NODE_NAME = /NODE_/i;
const ENVIRONMENT_BUILTIN = /^(?:export|declare|typeset|readonly|local|read|eval|source|set|unset|alias|function|env)$/i;
const PRINTF_VARIABLE = /^-v/;
const FUNCTION_DEFINITION = /\(\s*\)/;

const shapesEnvironment = ({ text }) => {
  const { words, assigned } = leadingParts(text);
  const leader = nameOf(words[0] || '');
  return assigned.length > 0 || ENVIRONMENT_BUILTIN.test(leader) || FUNCTION_DEFINITION.test(text)
    || (/^printf$/i.test(leader) && words.some((word) => PRINTF_VARIABLE.test(word)));
};

const shapesEnvironmentAnywhere = (command, pieces) => NODE_NAME.test(command.replace(SHELL_QUOTING, ''))
  || [...pieces].some(shapesEnvironment)
  || nodeLoadedModules(shellArgs(process.env.NODE_OPTIONS || '')).length > 0;

// The line is one call, at most preceded by `cd` moves: nothing else in it can set up the call's environment.
const isLoneCall = (parts) => !parts.ambiguous
  && [...parts].filter(({ text }) => text.trim() && nameOf(leadingWords(text)[0] || '') !== 'cd').length === 1;

function dropGroupOpen(words) {
  const rest = words[0].replace(GROUP_OPEN, '');
  if (rest) words[0] = rest;
  else words.shift();
}

function dropTimeoutWrapper(words) {
  words.shift();
  while (words.length && words[0].startsWith('-')) words.shift();
  if (words.length && DURATION.test(words[0])) words.shift();
}

export const leaderOf = (text) => nameOf(leadingWords(text)[0] || '');

// The text with each `$(...)` and `` `...` `` cut out, and the commands those held.
function splitSubstitutions(text) {
  let outer = '';
  const inner = [];
  for (let i = 0; i < text.length; i++) {
    if (text.startsWith(SUBSTITUTION_OPEN, i)) {
      let depth = 1;
      let j = i + SUBSTITUTION_OPEN.length;
      for (; j < text.length && depth; j++) depth += text[j] === '(' ? 1 : text[j] === ')' ? -1 : 0;
      inner.push(text.slice(i + SUBSTITUTION_OPEN.length, depth ? j : j - 1));
      i = j - 1;
    } else if (text[i] === '`' && text.indexOf('`', i + 1) > i) {
      const end = text.indexOf('`', i + 1);
      inner.push(text.slice(i + 1, end));
      i = end;
    } else {
      outer += text[i];
    }
  }
  return { outer, inner };
}

// A redirect that could write a source file of `root`: its target is unresolved, or a source path inside the repo.
// A line whose quoting cannot be trusted fails closed: any `>` in it may be a redirect.
function redirectsIntoSource(command, { root, shell, cwd }) {
  const parts = segments(command, { shell });
  if (parts.ambiguous) return parts.text.includes('>');
  return redirectTargets(parts.text, true, shell).some((raw) => {
    const target = raw.replace(/^["']|["']$/g, '');
    if (NULL_DEVICE.test(target)) return false;
    if (UNRESOLVED_TARGET.test(target)) return true;
    return isSourcePath(target) && !landsOutsideRepo(target, root, cwd);
  });
}

// A node test run whose every file sits inside the repo: a scratchpad or unresolved path is a script of unknown origin.
function isTestRun(args, ctx) {
  const files = nodeTestFiles(args);
  return files !== null && files.every((f) => !UNRESOLVED_TARGET.test(f) && !landsOutsideRepo(f, ctx.root, ctx.cwd));
}

// A cp or mv in the proven shape (shell-copy-target.mjs: plain literal operands, options that cannot move the destination) whose every
// landing, including a name inside a destination that is a directory, is no hand-authored source path writes no source file.
const COPY_TOOL = /^(?:cp|mv)$/i;
const COPY_CALL = /^\s*(cp|mv)\s+([\s\S]*)$/i;

function copiesNoSource(text) {
  const call = COPY_CALL.exec(text);
  const { proven } = call ? copyTargets(call[1], call[2]) : {};
  if (!proven) return false;
  return [...proven.landings, ...proven.under, proven.destination, proven.directory].filter(Boolean).every((path) => !isSourcePath(path));
}

function inertSegment(text, ctx) {
  const { outer, inner } = splitSubstitutions(text);
  if (!inner.every((c) => isInert(c, ctx))) return false;
  const words = leadingWords(outer);
  if (!words.length || KEYWORD_ONLY.test(words[0])) return true;
  const move = moveLinesCall(outer, ctx.cwd);
  if (move) return !move.problem;
  const leader = nameOf(words[0]);
  if (GENERATORS.test(leader)) return true;
  if (KIT_TOOL.test(leader)) return !ctx.shaped;
  if (COPY_TOOL.test(leader)) return !ctx.intoSource && copiesNoSource(outer);
  const readsOnly = READERS.test(leader) || PURE_READERS.test(leader) || DIRECTORY_MAKERS.test(leader) || (/^sed$/i.test(leader) && !SED_IN_PLACE.test(outer)) || (AWK.test(leader) && !AWK_WRITES.test(outer));
  const psReads = PS_READERS.test(leader) && !PS_WRITES.test(outer);
  if (readsOnly || psReads || BUILT_EXE.test(words[0])) return !ctx.intoSource;
  if (BUILDS.test(leader)) {
    const run = words.indexOf(BUILDS_RUN);
    return !ctx.intoSource && (run < 0 || (run + 1 < words.length && isInert(words[run + 1], ctx)));
  }
  if (!/^node$/i.test(leader)) return false;
  const args = words.slice(1);
  const script = nodeScriptName(args);
  const byPath = !ctx.intoSource && !ctx.shaped && (BROKER_CLIENT.test(script) || (ctx.lone && isKitRuntimeScript(nodeScriptPath(args), ctx.cwd)));
  return (KIT_TOOL.test(script) && !ctx.shaped) || isTestRun(args, ctx) || byPath;
}

function isInert(command, ctx) {
  const parts = segments(command, { shell: ctx.shell });
  const pieces = parts.ambiguous ? blindSegments(command) : parts;
  return [...pieces].every(({ text }) => !text.trim() || inertSegment(text, ctx));
}

export function isInertCommand(command, { root, shell = '' } = {}) {
  const text = String(command || '');
  const cwd = commandCwd(text, root);
  const parts = segments(text, { shell });
  const pieces = parts.ambiguous ? blindSegments(text) : parts;
  return isInert(text, { shell, root, cwd, intoSource: redirectsIntoSource(text, { root, shell, cwd }), shaped: shapesEnvironmentAnywhere(text, pieces), lone: isLoneCall(parts) });
}

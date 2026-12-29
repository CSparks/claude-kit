// build-wrap.mjs — put the build-budget shims ahead of cargo for one shell command (KIT-D135).
//
//   shimmedCommand(command, toolName, shimDir?, writer?, cwd?) -> the command with PATH led by bin/build-shims, or null when it
//   needs none; a build the command starts from a script counts (build-scripts.mjs, read from `cwd`, KIT-T2236)
// The shims (cargo, cargo-nextest, cargo-ndk) take cores from the machine build budget before the real tool runs.
// `writer` (session|agent, lib/tool-writes.mjs) is exported as CLAUDE_KIT_BUILD_WRITER so the build's hold names who started
// it and that writer's own edits pass the write-time build guard (hooks/lib/build-write-hold.mjs, KIT-T1114).
// `builds --wait` and `builds --run` calls carry the writer too (no shim path: their children get the shims from the worker).
//   splitGitCalls(command, shell?) -> null, or { build, git }: the chain without its git pieces, and the git pieces alone;
//   null too when the call needs only the writer export (a builds call, no cargo of its own): git beside it stays in one call
// A command that runs a broker script is left alone: the broker holds its own cores and the shims would queue it twice.

import { dirname, resolve } from 'node:path';
import './under-test.mjs';
import { fileURLToPath } from 'node:url';
import { brokerCalls, toolCalls, usesTool } from './broker-calls.mjs';
import { scriptStartsBuild } from './build-scripts.mjs';
import { gitCalls } from './git-calls.mjs';
import { segments } from './shell-segments.mjs';
import { WRITER_ENV } from './writer-env.mjs';

const BUILD_TOOL = /^cargo(?:-nextest|-ndk)?(?:\.exe)?$/i;
const SHIM_DIR = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..', 'bin', 'build-shims');
export { WRITER_ENV };
const posixPath = (p) => p.replace(/\\/g, '/').replace(/^([A-Za-z]):/, (_, d) => `/${d.toLowerCase()}`);
const safeWriter = (w) => String(w || '').replace(/[^\w.|-]/g, '_');

// `builds --wait` needs the writer too: a wait without it opens windows no build of the same agent can tell are its own (KIT-T1281).
// `builds --run` records it in its run record and hands it to the build's hold, so the agent's own edits pass its own build (KIT-T1320).
// `builds --cancel` names the session asking, which may end only its own runs (KIT-T2529).
const BUILDS_TOOL = /^builds(?:\.cmd)?$/i;
const BUILDS_WRITER_FLAG = /^--(?:wait|run|cancel)\b/;
const isBuildsWriterCall = (text) => toolCalls(text, BUILDS_TOOL).some((args) => BUILDS_WRITER_FLAG.test(args.find((w) => !/^["']/.test(w)) || ''));

// A builds call with no cargo of its own needs only the writer export, which the git gate accepts beside a git call (KIT-T2095).
const needsOnlyWriter = (text) => isBuildsWriterCall(text) && !usesTool(text, BUILD_TOOL);

const isBuildPiece = (text) => usesTool(text, BUILD_TOOL) || isBuildsWriterCall(text);

const joinPieces = (kept) => kept.reduce((acc, p, i) => (i === 0 ? p.text.trim() : `${acc} ${p.after} ${p.text.trim()}`), '');

// splitGitCalls(command, shell) -> null when the command holds no git call, else { build, git }: the pieces of the chain
// without a git call, and the git-only pieces, each joined by its own operators. `build` is null when a build piece also
// holds a git call or the quoting is ambiguous: the two cannot be told apart.
export function splitGitCalls(command, shell = 'bash') {
  const text = String(command || '');
  if (needsOnlyWriter(text) || !gitCalls(text, { shell }).length) return null;
  const parts = segments(text, { shell });
  if (parts.ambiguous) return { build: null, git: null };
  const pieces = [...parts].filter((p) => p.text.trim());
  const isGitOnly = (p) => !isBuildPiece(p.text) && gitCalls(p.text, { shell }).length > 0;
  const build = pieces.filter((p) => !isGitOnly(p));
  const clean = !build.some((p) => gitCalls(p.text, { shell }).length);
  return { build: clean ? joinPieces(build) : null, git: joinPieces(pieces.filter(isGitOnly)) };
}

export function shimmedCommand(command, toolName, shimDir = SHIM_DIR, writer = '', cwd = process.cwd()) {
  const text = String(command || '');
  const who = safeWriter(writer);
  if (who && isBuildsWriterCall(text) && !usesTool(text, BUILD_TOOL) && !text.includes(WRITER_ENV)) {
    return toolName === 'PowerShell' ? `$env:${WRITER_ENV} = '${who}'; ${text}` : `export ${WRITER_ENV}='${who}'; ${text}`;
  }
  if (text.includes('build-shims') || brokerCalls(text).length) return null;
  if (!usesTool(text, BUILD_TOOL) && !scriptStartsBuild(text, cwd)) return null;
  if (toolName === 'PowerShell') return `${who ? `$env:${WRITER_ENV} = '${who}'; ` : ''}$env:PATH = '${shimDir};' + $env:PATH; ${text}`;
  const dir = process.platform === 'win32' ? posixPath(shimDir) : shimDir;
  return `${who ? `export ${WRITER_ENV}='${who}'; ` : ''}export PATH="${dir}:$PATH"; ${text}`;
}

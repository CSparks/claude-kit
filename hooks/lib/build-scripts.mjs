// build-scripts.mjs — does a shell command start a Rust build past a wrapper or from a script it names (KIT-T2236)?
//
//   scriptStartsBuild(command, cwd) -> true when the command runs a cargo, cargo-nextest or cargo-ndk call behind a wrapper
//     (time, env, nice, timeout), or a script it runs, by path, through a shell, node, python or an npm/pnpm/yarn script,
//     holds such a call, followed MAX_DEPTH scripts deep
// Only a call the shims on PATH can catch counts: a tool named by its full path reaches that file whatever PATH says, and on
// Windows a program started without a shell resolves cargo.exe alone, which no shim folder holds.

import { readFileSync, statSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { usesTool } from './broker-calls.mjs';
import { segments, toPath } from './shell-segments.mjs';

const MAX_DEPTH = 4;
const MAX_SCRIPT_BYTES = 1 << 18;
const BUILD_TOOL = /^cargo(?:-nextest|-ndk)?(?:\.exe)?$/i;
const TOOL = 'cargo(?:-nextest|-ndk)?(?:\\.exe)?';
// cargo at a command position of a script line: the start, after an operator or a keyword, past any assignments.
const SCRIPT_CALL = new RegExp(`(?:^|[;&|(\`{!]|\\b(?:if|while|until|then|do|else|exec|time|nice|env|call)\\s)[ \\t]*(?:[A-Za-z_]\\w*=\\S*[ \\t]+)*${TOOL}(?=[ \\t\\r;&|)]|$)`, 'im');
const SHELL_CALL = new RegExp(`\\b(?:exec|execSync|system|popen)\\s*\\(\\s*['"\`]${TOOL}\\b`);
const SPAWN_CALL = new RegExp(`\\b(?:spawn|spawnSync|execFile|execFileSync|run|call|check_call|check_output|Popen)\\s*\\(\\s*\\[?\\s*['"\`]${TOOL}\\b`);
const WITH_SHELL = /\bshell\s*[:=]\s*(?:true|True)\b/;
const COMMENT_LINE = /^\s*(?:#|::|rem\s|\/\/).*$/gim;

const SKIPPED = /^(?:[A-Za-z_]\w*=.*|do|then|else|elif|while|until|if|!|\{|&|time|exec|env|call|command)$/i;
// A wrapper whose own flags and numbers stand before the command it runs: `nice -n 5`, `timeout 600`.
const WRAPPERS_WITH_OPERANDS = /^(?:nice|timeout|stdbuf|nohup)$/i;
const WRAPPER_OPERAND = /^(?:-.*|\d+[smhd]?)$/;
const SHELLS = /^(?:bash|sh|zsh|dash)$/i;
const POWERSHELLS = /^(?:pwsh|powershell)$/i;
const INTERPRETERS = /^(?:node|python3?|py)$/i;
const PACKAGE_RUNNERS = /^(?:npm|pnpm|yarn)$/i;
const CHANGE_DIR = /^(?:cd|pushd|set-location)$/i;
const SHELL_FILE = /\.(?:sh|bash|ps1|cmd|bat)$/i;
const CODE_FILE = /\.(?:[cm]?js|ts|py)$/i;
const SHEBANG = /^#!.*\b(?:bash|sh|zsh|dash)\b/;

const unquote = (w) => w.replace(/^(["'])([\s\S]*)\1$/, '$2');
// A quoted part stays with the word it is written in: `RUSTFLAGS="-C x"` is one word.
const words = (text) => (text.trim().match(/(?:"[^"]*"|'[^']*'|[^\s"'])+|\S+/g) || []).map(unquote);

// The call a segment makes, past keywords, assignments and wrapper commands.
function commandOf(all) {
  let i = 0;
  while (i < all.length) {
    if (SKIPPED.test(all[i])) i += 1;
    else if (WRAPPERS_WITH_OPERANDS.test(all[i])) for (i += 1; i < all.length && WRAPPER_OPERAND.test(all[i]); i += 1);
    else break;
  }
  return all.slice(i);
}
const nameOf = (w) => w.replace(/\\/g, '/').split('/').pop().replace(/\.(?:exe|cmd)$/i, '');
const at = (dir, path) => resolve(dir, toPath(path.replace(/\\/g, '/')));
const operand = (args) => args.find((a) => !a.startsWith('-')) || '';

function read(path) {
  try {
    const stat = statSync(path);
    return stat.isFile() && stat.size <= MAX_SCRIPT_BYTES ? readFileSync(path, 'utf8') : '';
  } catch {
    return '';
  }
}

// A relative path is looked for from the working directory, then beside the script that names it.
function find(path, ctx) {
  for (const dir of [ctx.cwd, ctx.beside].filter(Boolean)) {
    const full = at(dir, path);
    const text = read(full);
    if (text) return { full, text };
  }
  return null;
}

function codeStartsBuild(text) {
  const code = text.replace(COMMENT_LINE, '');
  if (SHELL_CALL.test(code)) return true;
  return SPAWN_CALL.test(code) && (process.platform !== 'win32' || WITH_SHELL.test(code));
}

function fileStartsBuild(path, ctx, kind) {
  const found = path && find(path, ctx);
  if (!found) return false;
  if (kind === 'code') return codeStartsBuild(found.text);
  if (kind === 'bare' && !SHEBANG.test(found.text)) return false;
  const text = found.text.replace(COMMENT_LINE, '');
  return SCRIPT_CALL.test(text) || scan(text, { cwd: ctx.cwd, beside: dirname(found.full), depth: ctx.depth + 1 });
}

function packageStartsBuild(args, ctx) {
  const flag = args.findIndex((a) => a === '--prefix' || a === '-C' || a === '--dir' || a === '--cwd');
  const dir = flag < 0 ? ctx.cwd : at(ctx.cwd, args[flag + 1] || '.');
  const rest = args.filter((a, i) => !a.startsWith('-') && !(flag >= 0 && i === flag + 1));
  const name = rest[0] === 'run' || rest[0] === 'run-script' ? rest[1] : rest[0];
  let scripts = {};
  try { scripts = JSON.parse(read(resolve(dir, 'package.json'))).scripts || {}; } catch { return false; }
  return [`pre${name}`, name, `post${name}`].map((key) => scripts[key]).filter((s) => typeof s === 'string')
    .some((s) => usesTool(s, BUILD_TOOL) || scan(s, { cwd: dir, depth: ctx.depth + 1 }));
}

const nested = (command, ctx) => usesTool(command, BUILD_TOOL) || scan(command, { ...ctx, depth: ctx.depth + 1 });

function callStartsBuild([head, ...args], ctx) {
  const name = nameOf(head);
  if (SHELLS.test(name)) {
    const inline = args.findIndex((a) => /^-[a-z]*c$/.test(a));
    return inline >= 0 ? nested(args[inline + 1] || '', ctx) : fileStartsBuild(operand(args), ctx, 'shell');
  }
  if (head === '.' || head === 'source') return fileStartsBuild(args[0], ctx, 'shell');
  if (POWERSHELLS.test(name)) {
    const inline = args.findIndex((a) => /^-(?:c|command)$/i.test(a));
    return inline >= 0 ? nested(args.slice(inline + 1).join(' '), ctx) : fileStartsBuild(args.find((a) => /\.ps1$/i.test(a)), ctx, 'shell');
  }
  if (name.toLowerCase() === 'cmd') return nested(args.filter((a) => !/^\/{1,2}[a-z]$/i.test(a)).join(' '), ctx);
  if (INTERPRETERS.test(name)) return fileStartsBuild(args.find((a) => CODE_FILE.test(a)), ctx, 'code');
  if (PACKAGE_RUNNERS.test(name)) return packageStartsBuild(args, ctx);
  if (SHELL_FILE.test(head)) return fileStartsBuild(head, ctx, 'shell');
  return /[\\/]/.test(head) && fileStartsBuild(head, ctx, 'bare');
}

function scan(command, ctx) {
  if (ctx.depth > MAX_DEPTH) return false;
  let { cwd } = ctx;
  for (const { text } of segments(String(command || ''))) {
    const call = commandOf(words(text));
    if (!call.length) continue;
    if (BUILD_TOOL.test(call[0])) return true;
    if (CHANGE_DIR.test(call[0])) cwd = at(cwd, operand(call.slice(1)) || '.');
    else if (callStartsBuild(call, { ...ctx, cwd })) return true;
  }
  return false;
}

export const scriptStartsBuild = (command, cwd = process.cwd()) => scan(command, { cwd, depth: 0 });

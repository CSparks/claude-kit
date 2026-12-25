// git-grep-revision.mjs — the revisions a `git grep` searches, and the `q code --rev` line that answers it (KIT-T2033).
// `q code <text> --dir <path>` reads the working tree, so a refusal of `git grep <text> origin/main -- hooks` that names it
// points at files the caller did not ask for; `q code <text> --rev <rev> --path <p>` reads the committed files.
//
//   grepRevisions(args, { cwd }) -> [revision]   the operands of `git grep` args (the tokens after `grep`) that name a commit
//     in the repository at `cwd`: those before `--`, after the pattern (an operand cut by `--` names a revision by git's rule;
//     with no `--`, git itself decides, so each operand is asked of `git rev-parse`)
//   grepPathspecs(args, revisions) -> [path]   the pathspecs the same call names
//   revisionLine({ q, pattern, regex, revision, paths }) -> string   the exact q command (`<text>` when no pattern was read)
//   revisionMsg({ command, call, args, q, cwd }) -> string   the refusal text naming that command, '' when no revision is named

import { execFileSync } from 'node:child_process';
import { useTree } from '../../lib/agent-gate-guide.mjs';
import { searchPaths } from './search-targets.mjs';

const RESOLVE_TIMEOUT_MS = 5000;
const unquote = (a) => a.replace(/^["']|["']$/g, '');

const namesCommit = (operand, cwd) => {
  try {
    execFileSync('git', ['rev-parse', '--verify', '--quiet', `${operand}^{commit}`], { cwd, stdio: 'ignore', timeout: RESOLVE_TIMEOUT_MS });
    return true;
  } catch {
    return false;
  }
};

export function grepRevisions(args, { cwd = process.cwd() } = {}) {
  const dashes = args.indexOf('--');
  const before = dashes >= 0 ? args.slice(0, dashes) : args;
  return searchPaths(before).map(unquote).filter((operand) => operand && !operand.startsWith('-') && namesCommit(operand, cwd));
}

const quoted = (text) => (/^[\w./@~^-]+$/.test(text) ? text :`'${text.replace(/'/g, `'\\''`)}'`);

/** The pathspecs of a `git grep` (after `--`, else the operands that are no revision). */
export function grepPathspecs(args, revisions) {
  const dashes = args.indexOf('--');
  return dashes >= 0 ? args.slice(dashes + 1).map(unquote) : searchPaths(args).map(unquote).filter((o) => !revisions.includes(o));
}

const SHOWN_CHARS = 120;
const ELLIPSIS = '...';
const shown = (text) => (text.length > SHOWN_CHARS ? text.slice(0, SHOWN_CHARS - ELLIPSIS.length) + ELLIPSIS : text);

/**
 * The refusal of a `git grep` of a revision, naming the `q code --rev` equivalent; '' when the call names no revision.
 * `call` is the classified search ({ pattern, shape }), `command` the refused text.
 */
export function revisionMsg({ command, call, args, q, cwd }) {
  const [revision] = grepRevisions(args, { cwd });
  if (!revision) return '';
  const exact = revisionLine({ q, pattern: call && call.pattern, regex: Boolean(call) && call.shape === 'regex', revision, paths: grepPathspecs(args, [revision]) });
  return [
    '',
    'BLOCKED: grepping the committed source to discover code.',
    `  ${shown(command)}`,
    '',
    useTree(exact, q),
    '',
    `Exact equivalent:  ${exact}`,
    'q code --rev reads the files as committed at that revision, straight from git, with no checkout; hits read path@rev:line. Without --rev q searches the working tree.',
    '',
  ].join('\n');
}

export function revisionLine({ q, pattern, regex, revision, paths = [] }) {
  const scope = paths.map((p) => ` --path ${quoted(p)}`).join('');
  return `node "${q}" code ${pattern ? quoted(pattern) : '<text>'}${regex ? ' --regex' : ''} --rev ${quoted(revision)}${scope}`;
}

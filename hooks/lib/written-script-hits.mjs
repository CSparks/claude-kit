// written-script-hits.mjs — the hits of a script one command line writes and then runs (KIT-T1974).
//   writtenScriptHits(raw, parts, options, scan, startDir) -> [hit]
// The file does not exist when the hook runs, so the scan never reads it. A heredoc body (read from the raw line: the data-consumer cut
// removes it from the scanned text) or the quoted words of a redirecting command are the file's text. A later segment that names the
// path, or its file name, and runs an interpreter, a shell or the file itself runs that text: codeHit judges it, and unless every
// interpreter that runs it is proven inert (inert-code-body.mjs) it is scanned as shell text too, in the directory of the running
// segment. `scan` is scanAllShellWrites; `options` its options.

import { provenInert } from './inert-code-body.mjs';
import { splitHeredocs } from './heredoc-split.mjs';
import { redirectTargets } from './redirect-targets.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { words } from './shell-lexer.mjs';

const PYTHON = /(?<![\w.-])(?:python[\d.]*|pypy[\d.]*|py)(?:\.exe)?(?![\w-])/i;
const NODE = /(?<![\w.-])node(?:js)?(?:\.exe)?(?![\w-])/i;
const SHELL = /(?<![\w.-])(?:(?:ba|z|da|k|c|tc|fi|a)?sh|source|eval|exec|pwsh|powershell)(?![\w-])|^\s*\.\s/i;
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const fileName = (path) => path.replace(/.*[\\/]/, '') || path;
const listed = (found) => [].concat(found || []);

function writtenScripts(raw, parts, shell) {
  const heredocs = (splitHeredocs(raw, { shell })?.heredocs ?? []).flatMap(({ body, targets }) => targets.map((path) => ({ path, body })));
  const quoted = parts.flatMap(({ text }) => {
    const targets = text.includes('<<') ? [] : redirectTargets(text, false, shell);
    const body = words(text, { shell }).filter((word) => !word.redirect).map((word) => word.value).join('\n');
    return targets.map((path) => ({ path, body }));
  });
  return [...heredocs, ...quoted].filter(({ body }) => body.trim());
}

/** The kinds of interpreter ('python', 'node', 'shell') a segment runs the file with; empty when it only mentions the file. */
function runKinds(text, path, shell) {
  if (!text.includes(path) && !text.includes(fileName(path))) return [];
  if (redirectTargets(text, false, shell).includes(path)) return [];
  const lead = words(text, { shell }).find((word) => !word.redirect && !ASSIGNMENT.test(word.value))?.value ?? '';
  const direct = lead === path || fileName(lead) === fileName(path);
  return [PYTHON.test(text) && 'python', NODE.test(text) && 'node', (SHELL.test(text) || direct) && 'shell'].filter(Boolean);
}

export function writtenScriptHits(raw, parts, options, scan, startDir) {
  const { shell = '', codeHit } = options;
  const scripts = writtenScripts(raw, parts, shell);
  if (!scripts.length) return [];
  return parts.flatMap((segment, index) => {
    const dir = commandCwd(raw, startDir, { upto: index, shell });
    return scripts.flatMap(({ path, body }) => {
      const kinds = runKinds(segment.text, path, shell);
      if (!kinds.length) return [];
      const code = listed(codeHit(body)).map((found) => ({ ...found, from: found.from || dir }));
      const inert = kinds.every((kind) => kind !== 'shell' && provenInert(body, kind));
      const text = inert ? [] : scan(body, { ...options, cwd: dir, codeFed: false, outer: null })
        .map((found) => ({ ...found, from: found.from || commandCwd(body, dir, { upto: found.segment, shell }) }));
      return [...code, ...text];
    });
  });
}

// written-script-hits.mjs — the hits of a script one command line writes and then runs (KIT-T1974, KIT-T1976).
//   writtenScriptHits(raw, parts, options, scan, startDir, blind) -> [hit]
// The file does not exist when the hook runs. Its text is a heredoc body (read from the raw line) or the quoted words of a redirecting
// command. A segment that names the path, as anything but an output redirect target, and runs an interpreter, a shell or the file
// (alone or in a pipeline that reads it) runs that text: codeHit judges it, and unless every interpreter is proven inert it is scanned
// as shell text too. Names compare as words after the line's variables expand; a glob or unresolved name matches every written file;
// a copy of a written file is one. Heredocs the splitter cannot read, beside a runner, make the raw line judged whole.
// `scan` is scanAllShellWrites; `blind(text, dir)` is its write-word search that ignores quoting.

import { provenInert } from './inert-code-body.mjs';
import { splitHeredocs } from './heredoc-split.mjs';
import { unreadHit } from './code-fed-hits.mjs';
import { redirectTargets } from './redirect-targets.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { lex } from './shell-lexer.mjs';
import { assignedValues, expandVariables } from './shell-variables.mjs';

const PYTHON = /(?<![\w.-])(?:python[\d.]*|pypy[\d.]*|py)(?:\.exe)?(?![\w-])/i;
const NODE = /(?<![\w.-])node(?:js)?(?:\.exe)?(?![\w-])/i;
const SHELL = /(?<![\w.-])(?:(?:ba|z|da|k|c|tc|fi|a)?sh|source|eval|exec|pwsh|powershell)(?![\w-])|^\s*\.\s/i;
const FILE_LEAD = /^\s*(?:\.{0,2}\/|~)/;
const READER = /^(?:cat|less|more|head|tail|wc|ls|stat|file|diff|cmp|rm|chmod|touch|grep|egrep|fgrep|rg|echo|printf|test|\[|md5sum|sha\d*sum)$/i;
const COPIER = /^(?:cp|mv|install|ln|rsync|copy|move|copy-item|move-item)$/i;
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const GLOB = /[*?[]/;
const SPAN_LENGTH = 80;
const fileName = (path) => path.replace(/.*[\\/]/, '') || path;
const OPEN_PIECE = /^[\w.\/~:-]*(?:\$\{?\w+\}?|[*?]|\[[^\]\s]+\])[\w.\/~:*?${}\[\]-]*$/;
const openWord = (word) => word.split(/\s+/).some((piece) => OPEN_PIECE.test(piece));
const openPath = (path) => path.includes('$') || path.includes('`') || GLOB.test(path);
const sameFile = (word, path) => word === path || fileName(word) === fileName(path) || openWord(word) || openPath(path);
const listed = (found) => [].concat(found || []);

/** The words of a segment after the line's variables expand: each with its value and whether it is an output or an input redirect target. */
function wordsOf(text, vars, shell) {
  const { tokens } = lex(expandVariables(text, vars, shell), { shell });
  return tokens.flatMap((token, i) => {
    if (token.kind !== 'word') return [];
    const op = tokens[i - 1]?.kind === 'redirect' ? tokens[i - 1].op : '';
    return [{ value: token.value, output: op.includes('>'), input: op.includes('<'), redirect: token.redirect }];
  });
}

function writtenScripts(parts, shell, split) {
  const heredocs = split.heredocs.flatMap(({ body, targets }) => targets.map((path) => ({ path, body })));
  const quoted = parts.flatMap(({ text }, segment) => {
    const targets = text.includes('<<') ? [] : redirectTargets(text, false, shell);
    const body = wordsOf(text, undefined, shell).filter((word) => !word.redirect).map((word) => word.value).join('\n');
    return targets.map((path) => ({ path, body, segment }));
  });
  return [...heredocs, ...quoted].filter(({ body }) => body.trim());
}

const readsFile = (words, path) => words.some((word) => !word.output && !word.value.startsWith('-') && sameFile(word.value, path));

/** Every copy of a written file, found through the line's copy, move and link segments, is a written file with the same text. */
function withCopies(scripts, words) {
  const all = [...scripts];
  for (let pass = 0; pass < words.length; pass++) {
    for (const segment of words) {
      const operands = segment.filter((word) => !word.output && !word.value.startsWith('-'));
      const lead = operands.find((word) => !ASSIGNMENT.test(word.value))?.value ?? '';
      if (!COPIER.test(lead) || operands.length <= 2) continue;
      const target = operands.at(-1).value;
      for (const script of all.slice()) {
        if (operands.slice(1, -1).some((word) => sameFile(word.value, script.path)) && !all.some((s) => s.path === target)) all.push({ path: target, body: script.body, segment: script.segment });
      }
    }
  }
  return all;
}

/** The interpreter kinds ('python', 'node', 'shell') the pipeline that holds a segment runs the file with. */
function runKinds(unitText, segmentWords, path) {
  const lead = segmentWords.filter((word) => !word.redirect).find((word) => !ASSIGNMENT.test(word.value))?.value ?? '';
  const direct = lead && !READER.test(lead) && !COPIER.test(lead) && sameFile(lead, path) && FILE_LEAD.test(lead);
  return [PYTHON.test(unitText) && 'python', NODE.test(unitText) && 'node', (SHELL.test(unitText) || direct) && 'shell'].filter(Boolean);
}

function unreadLine(raw, parts, options, startDir, blind) {
  const runs = parts.some(({ text }) => !text.includes('<<') && (PYTHON.test(text) || NODE.test(text) || SHELL.test(text) || FILE_LEAD.test(text)));
  if (!runs || !/<<(?!<)/.test(raw)) return [];
  const code = listed(options.codeHit(raw)).map((found) => ({ ...found, from: found.from || startDir }));
  const trigger = blind(raw, startDir);
  const ambiguity = { reason: 'a heredoc the scan cannot read exactly, and a command that runs an interpreter, a shell or a file', at: 0, span: raw.slice(0, SPAN_LENGTH), trigger };
  return [...code, ...(trigger ? [unreadHit(options.ambiguous, ambiguity)] : [])];
}

export function writtenScriptHits(raw, parts, options, scan, startDir, blind) {
  const { shell = '', codeHit } = options;
  const split = splitHeredocs(raw, { shell });
  if (!split) return unreadLine(raw, parts, options, startDir, blind);
  const assigned = assignedValues(parts, shell);
  const words = parts.map((segment) => wordsOf(segment.text, assigned.get(segment), shell));
  const scripts = withCopies(writtenScripts(parts, shell, split), words);
  if (!scripts.length) return [];
  const unitOf = (index) => {
    let first = index;
    let last = index;
    while (first > 0 && parts[first].after === '|') first--;
    while (last + 1 < parts.length && parts[last + 1].after === '|') last++;
    return parts.slice(first, last + 1).map((segment) => segment.text).join(' | ');
  };
  const seen = new Set();
  return parts.flatMap((segment, index) => {
    const dir = commandCwd(raw, startDir, { upto: index, shell });
    return scripts.flatMap(({ path, body, segment: writer }, which) => {
      if (writer === index) return [];
      const resolved = expandVariables(path, assigned.get(segment), shell);
      const kinds = readsFile(words[index], resolved) ? runKinds(unitOf(index), words[index], resolved) : [];
      const key = `${which}:${dir}`;
      if (!kinds.length || seen.has(key)) return [];
      seen.add(key);
      const code = listed(codeHit(body)).map((found) => ({ ...found, from: found.from || dir }));
      const inert = kinds.every((kind) => kind !== 'shell' && provenInert(body, kind));
      const text = inert ? [] : scan(body, { ...options, cwd: dir, codeFed: false, outer: null })
        .map((found) => ({ ...found, from: found.from || commandCwd(body, dir, { upto: found.segment, shell }) }));
      return [...code, ...text];
    });
  });
}

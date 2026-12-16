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

const isOperand = (word) => !word.output && !word.value.startsWith('-');
const leadOf = (words) => words.filter((word) => isOperand(word) && !word.redirect).find((word) => !ASSIGNMENT.test(word.value))?.value ?? '';

/** The files a pipeline unit writes besides its copies: each output redirect target and each operand of a tee. */
function unitOutputs(unitWords) {
  const redirected = unitWords.filter((word) => word.output).map((word) => word.value);
  const teed = unitWords.flatMap((word, i) => (/^tee$/i.test(fileName(word.value)) && isOperand(word) ? unitWords.slice(i + 1).filter(isOperand).map((next) => next.value) : []));
  return [...redirected, ...teed];
}

/** Every copy of a written file is a written file with the same text: a copy, move or link segment, and any pipeline unit that reads it and writes a file. */
function withCopies(scripts, words, units) {
  const all = [...scripts];
  const add = (path, script) => { if (!all.some((s) => s.path === path && s.body === script.body)) all.push({ path, body: script.body, segment: script.segment }); };
  for (let pass = 0; pass < words.length; pass++) {
    for (const segment of words) {
      const operands = segment.filter(isOperand);
      if (!COPIER.test(leadOf(segment)) || operands.length <= 2) continue;
      for (const script of all.slice()) {
        if (operands.slice(1, -1).some((word) => sameFile(word.value, script.path))) add(operands.at(-1).value, script);
      }
    }
    for (const unit of units) {
      const unitWords = unit.flatMap((index) => words[index]);
      for (const script of all.slice()) {
        if (unitWords.some((word) => isOperand(word) && sameFile(word.value, script.path))) unitOutputs(unitWords).forEach((path) => add(path, script));
      }
    }
  }
  return all;
}

/** The interpreter kinds ('python', 'node', 'shell') the pipeline that holds a segment runs the file with. */
function runKinds(unitText, segmentWords, path) {
  const lead = segmentWords.filter((word) => !word.redirect).find((word) => !ASSIGNMENT.test(word.value))?.value ?? '';
  const direct = lead && !READER.test(lead) && !COPIER.test(lead) && sameFile(lead, path);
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

/** The pipeline units of the line: each a list of consecutive segment indexes joined by `|`. */
function pipelineUnits(parts) {
  const units = [];
  parts.forEach((segment, index) => {
    if (index > 0 && segment.after === '|') units.at(-1).push(index);
    else units.push([index]);
  });
  return units;
}

export function writtenScriptHits(raw, parts, options, scan, startDir, blind) {
  const { shell = '', codeHit } = options;
  const read = splitHeredocs(raw, { shell });
  const split = read || { heredocs: [] };
  const unread = read ? [] : unreadLine(raw, parts, options, startDir, blind);
  const assigned = assignedValues(parts, shell);
  const words = parts.map((segment) => wordsOf(segment.text, assigned.get(segment), shell));
  const units = pipelineUnits(parts);
  const scripts = withCopies(writtenScripts(parts, shell, split), words, units);
  if (!scripts.length) return unread;
  const unitOf = (index) => units.find((unit) => unit.includes(index)).map((member) => parts[member].text).join(' | ');
  const seen = new Set();
  const found = parts.flatMap((segment, index) => {
    const dir = commandCwd(raw, startDir, { upto: index, shell });
    return scripts.flatMap(({ path, body, segment: writer }, which) => {
      if (writer === index) return [];
      const resolved = expandVariables(path, assigned.get(segment), shell);
      const kinds = readsFile(words[index], resolved) ? runKinds(unitOf(index), words[index], resolved) : [];
      const key = `${which}:${dir}:${kinds.join()}`;
      if (!kinds.length || seen.has(key)) return [];
      seen.add(key);
      const code = listed(codeHit(body)).map((hit) => ({ ...hit, from: hit.from || dir }));
      const inert = kinds.every((kind) => kind !== 'shell' && provenInert(body, kind));
      const text = inert ? [] : scan(body, { ...options, cwd: dir, codeFed: false, outer: null })
        .map((hit) => ({ ...hit, from: hit.from || commandCwd(body, dir, { upto: hit.segment, shell }) }));
      return [...code, ...text];
    });
  });
  return [...unread, ...found];
}

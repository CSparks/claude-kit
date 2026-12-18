// heredoc-split.mjs — cuts the heredoc bodies an interpreter reads out of a shell line (KIT-T1967, KIT-T1970, KIT-T1971, KIT-T1973).
//   splitHeredocs(cmd, { shell }) -> { bare, expanded: [{ text, at }], heredocs: [{ body, quoted, targets }], codeAts, exact, pipedCode } | null
//   heredocs: every heredoc body of the line with the files its command writes (`> f`, `>> f`, `tee f`), the lead word of its command
//   (`lead`), where its operator and delimiter word stand (`operator`), where its body and terminator line stand (`span`) and whether
//   `bare` cut it (`cut`); all offsets are into the line passed in.
//   bare: the line without the body of each heredoc whose command is node or python and whose body is provenInert; every other
//   body stays in it. expanded: those bodies whose delimiter is unquoted (the shell runs their `$(...)`), `at` the segment index of
//   the line that opened them. codeAts: the segment index of each segment a heredoc, a here-string, a `<` redirect or a pipe feeds
//   when an interpreter word stands anywhere in it. exact: every interpreter mention of the line stands in such a segment, a cut
//   body or text that feeds nothing (inert-spans.mjs: kit verb prose, a lone `python -c` program); when it does not (`sh -c "python -"`, a loop reading the pipe) the indexes miss code. pipedCode: a pipe feeds a segment that runs an
//   interpreter. null whenever a form is not read exactly (a lexer mark other than a plain reader substitution inside double quotes,
//   a delimiter the lexer and the span reader disagree on, no terminator).

import { lex } from './shell-lexer.mjs';
import { heredocDelimiter, terminates } from './shell-lexer-spans.mjs';
import { SHELL_CAPABLE } from './shell-capable-code.mjs';
import { provenInert } from './inert-code-body.mjs';
import { INTERPRETER, inertSpans, readableMarks } from './inert-spans.mjs';

const NODE_NAME = String.raw`node(?:js)?(?:\.exe)?`;
const OTHER_NAME = String.raw`(?:python[\d.]*|pypy[\d.]*|py)(?:\.exe)?`;
const IMPORT_QUOTE = String.raw`(?:\bfrom|\bimport|\brequire\s*\(|\bimport\s*\()\s*['"\`]`;
const SPECIFIER_TAIL = String.raw`:[\w/]+['"\`]`;
// A node mention is exempt only as a module specifier: a quote that follows from, import or require( , then node:word and the closing quote.
export const INTERPRETER_MENTION = new RegExp(String.raw`(?<![\w.-])(?:(?<!${IMPORT_QUOTE})${NODE_NAME}(?![\w-])|${NODE_NAME}(?![\w-])(?!${SPECIFIER_TAIL})|${OTHER_NAME}(?![\w-]))`, 'gi');
const IMAGE_WORD = /(?:^|\/)(?:node(?:js)?|python[\d.]*|pypy[\d.]*)(?::[\w.-]+)?$/i;
const CONTAINER_RUNNER = /^(?:docker|podman|nerdctl)(?:\.exe)?$/i;
const NODE_LEAD = /^node/i;
const READ_ONLY_LEAD = /^(?:grep|egrep|fgrep|rg|ag|ack|pgrep|pkill|which|whereis|type|man|echo|printf)$/i;
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const UNREAD_LEAD = /[$`]/;
const WRAPPERS = /^(?:env|sudo|doas|command|builtin|exec|eval|nohup|time|nice|ionice|timeout|stdbuf|setsid|xargs|unbuffer|chroot|runuser|su|watch|caffeinate|script|strace|ltrace|taskset|chrt|flock|busybox|winpty|cmd|start|call|nsenter|unshare|systemd-run|fakeroot|fakechroot|proot|bwrap|firejail|setpriv|runas|ssh|sshpass|parallel|rlwrap|npx|pnpx|bunx|uvx|uv|pipx|poetry|pdm|hatch|conda|mamba|pyenv|nvm|fnm|volta|asdf|mise|direnv|dotenv|cross|wsl|msys2|cygwin|bash|sh|zsh|dash|ksh|pwsh|powershell|exec|gosu|su-exec|chpst|numactl|perf|valgrind|gdb|lldb|then|do|else|if|while|until|\{|!)$/i;
const SUBSTITUTION_OPEN = /^(?:`|\$\(|<\(|>\()$/;
const ARITHMETIC_INDEX = '$[';
const HEREDOC_OPS = new Set(['<<', '<<-']);
const PIPE = '|';
const BOUNDARY = new Set(['op', 'close']);

/** The body lines that follow `from` up to the terminator line, or null when none ends them: { end, next } (the body is [from, end)). */
function bodyFrom(text, from, heredoc) {
  let at = from;
  while (at < text.length) {
    const lineEnd = text.indexOf('\n', at);
    const next = lineEnd < 0 ? text.length : lineEnd + 1;
    if (terminates(text.slice(at, lineEnd < 0 ? text.length : lineEnd), heredoc)) return { end: at, next };
    at = next;
  }
  return null;
}

const nameOf = (token) => token.value.replace(/.*[\\/]/, '');
const isInterpreterWord = (token) => token.kind === 'word' && !token.redirect && INTERPRETER.test(nameOf(token));

/** The words of the segment that holds token `index`, redirect targets left out: its lead word (and token) and its interpreter tokens. */
function segmentWords(tokens, index) {
  let first = index;
  while (first > 0 && !['op', 'open', 'close'].includes(tokens[first - 1].kind)) first--;
  const words = [];
  for (let i = first; i < tokens.length && !BOUNDARY.has(tokens[i].kind); i++) {
    if (tokens[i].kind === 'word' && !tokens[i].redirect) words.push(tokens[i]);
  }
  const lead = words.find((token) => !ASSIGNMENT.test(nameOf(token)));
  const wrapped = lead && WRAPPERS.test(nameOf(lead)) ? words.slice(words.indexOf(lead) + 1) : [];
  const unread = [lead, ...wrapped].some((token) => token && UNREAD_LEAD.test(token.raw ?? ''));
  const container = words.some((token) => CONTAINER_RUNNER.test(nameOf(token)));
  const interpreters = words.filter((token) => isInterpreterWord(token) || (container && IMAGE_WORD.test(token.value)));
  const unreadImage = container && words.some((token) => UNREAD_LEAD.test(token.raw ?? ''));
  return { lead: lead ? nameOf(lead) : '', unread: unread || unreadImage, interpreters };
}

/** True when the token at `index` names an interpreter: its own name, or a node or python image word of a docker, podman or nerdctl segment. */
function interpreterAt(tokens, index) {
  const token = tokens[index];
  if (isInterpreterWord(token)) return true;
  return token.kind === 'word' && !token.redirect && IMAGE_WORD.test(token.value) && segmentWords(tokens, index).interpreters.includes(token);
}

const newlineOp = (text, token) => token.kind === 'op' && text[token.start] === '\n';

/** The files the segment holding token `index` writes: every `>` / `>>` target and, behind a `tee`, every operand. */
function outputTargets(tokens, index) {
  let first = index;
  while (first > 0 && !['op', 'open', 'close'].includes(tokens[first - 1].kind)) first--;
  const targets = [];
  let tee = false;
  for (let i = first; i < tokens.length && !BOUNDARY.has(tokens[i].kind); i++) {
    const token = tokens[i];
    if (token.kind === 'redirect' && token.op.includes('>') && tokens[i + 1]?.kind === 'word') targets.push(tokens[i + 1].value);
    else if (token.kind === 'word' && !token.redirect) {
      if (/^tee$/i.test(token.value.replace(/.*[\\/]/, ''))) tee = true;
      else if (tee && !token.value.startsWith('-')) targets.push(token.value);
    }
  }
  return targets;
}

/** True when the line names an interpreter by a raw mention or a lexer word, or leads a segment with a variable or substitution: a line the splitter cannot read still may feed code. */
export function namesInterpreter(cmd, { shell = '' } = {}) {
  const text = String(cmd);
  if (new RegExp(INTERPRETER_MENTION.source, 'i').test(text)) return true;
  const { tokens } = lex(text, { shell });
  let leading = true;
  return tokens.some((token, i) => {
    if (token.kind === 'open' && SUBSTITUTION_OPEN.test(token.op ?? '')) return leading;
    if (BOUNDARY.has(token.kind) || token.kind === 'open') { leading = true; return false; }
    if (token.kind !== 'word' || token.redirect) return false;
    if (interpreterAt(tokens, i)) return true;
    const lead = leading && !ASSIGNMENT.test(token.raw ?? '');
    if (lead) leading = false;
    return lead && UNREAD_LEAD.test(token.raw ?? '');
  });
}

const readsStdin = (token) => token.kind === 'heredoc' || (token.kind === 'redirect' && token.op.includes('<'));

export function splitHeredocs(cmd, { shell = '' } = {}) {
  const text = String(cmd);
  if (text.includes(ARITHMETIC_INDEX)) return null;
  const { tokens, marks } = lex(text, { shell });
  if (!readableMarks(text, marks)) return null;
  const opsBefore = [];
  let ops = 0;
  for (const token of tokens) { opsBefore.push(ops); if (token.kind === 'op') ops++; }
  let pending = [];
  const cuts = [];
  const expanded = [];
  const heredocs = [];
  const fedAts = new Set();
  const recorded = [];
  let unplaced = false;
  let pipedCode = false;
  const feeds = (index, at) => {
    const { lead, unread, interpreters } = segmentWords(tokens, index);
    if (interpreters.length || unread) fedAts.add(at);
    recorded.push(...interpreters.map((token) => [token.start, token.end]));
    unplaced = unplaced || unread;
    return { lead, interpreters: interpreters.length, unread };
  };
  let resume = 0;
  for (const [index, token] of tokens.entries()) {
    if (token.start < resume) continue;
    if (token.kind === 'op' && token.op === PIPE && tokens[index + 1]) {
      const { lead, interpreters, unread } = feeds(index + 1, opsBefore[index] + 1);
      if ((interpreters || unread) && !READ_ONLY_LEAD.test(lead)) pipedCode = true;
    } else if (readsStdin(token)) {
      const { lead } = feeds(index, opsBefore[index]);
      if (token.kind === 'heredoc' && HEREDOC_OPS.has(token.op)) {
        const delimiter = heredocDelimiter(text, token.end - token.op.length);
        const word = tokens[index + 1];
        if (!delimiter || delimiter.escaped || word?.kind !== 'word' || !word.redirect || word.end !== delimiter.end || word.value !== delimiter.word) return null;
        pending.push({ ...delimiter, lead, operator: [token.end - token.op.length, delimiter.end], kind: INTERPRETER.test(lead) ? (NODE_LEAD.test(lead) ? 'node' : 'python') : '', at: opsBefore[index], targets: outputTargets(tokens, index) });
      }
    } else if (pending.length && newlineOp(text, token)) {
      let from = token.end;
      for (const heredoc of pending) {
        const found = bodyFrom(text, from, heredoc);
        if (!found) return null;
        const body = text.slice(from, found.end);
        const cut = Boolean(heredoc.kind) && !SHELL_CAPABLE.test(body) && provenInert(body, heredoc.kind);
        heredocs.push({ body, quoted: heredoc.quoted, targets: heredoc.targets, lead: heredoc.lead, operator: heredoc.operator, span: [from, found.next], cut });
        if (cut) {
          cuts.push([from, found.next]);
          if (!heredoc.quoted) expanded.push({ text: body, at: heredoc.at });
        }
        from = found.next;
      }
      resume = from;
      pending = [];
    }
  }
  if (pending.length) return null;
  const bare = cuts.reduceRight((rest, [from, to]) => rest.slice(0, from) + rest.slice(to), text);
  const inert = inertSpans(text, { shell });
  const inRanges = (ranges, at) => ranges.some(([from, to]) => at >= from && at < to);
  const placed = (at) => inRanges(cuts, at) || inRanges(inert, at) || inRanges(recorded, at);
  const loose = tokens.some((token, i) => interpreterAt(tokens, i) && !placed(token.start))
    || [...text.matchAll(INTERPRETER_MENTION)].some((mention) => !placed(mention.index));
  const exact = !unplaced && !loose;
  return { bare, expanded, heredocs, codeAts: [...fedAts], exact, pipedCode: pipedCode || !exact };
}

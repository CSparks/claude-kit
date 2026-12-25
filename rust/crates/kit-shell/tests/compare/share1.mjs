// Share 1 of kit-shell: the functions compared, each answering one case string.

import { pathToFileURL } from 'node:url';
import path from 'node:path';

const repo = path.resolve(import.meta.dirname, '../../../../..');
const load = (file) => import(pathToFileURL(path.join(repo, file)).href);
const lib = (name) => load(`hooks/lib/${name}.mjs`);

const lexer = await lib('shell-lexer');
const spans = await lib('shell-lexer-spans');
const seg = await lib('shell-segments');
const { belongsToRedirection } = await lib('redirection-operator');
const data = await lib('data-command');
const temp = await lib('temp-variables');
const cwd = await lib('shell-cwd');
const { gitCommand } = await lib('git-subcommand');
const lead = await lib('command-lead');
const runner = await lib('runner-texts');
const { unreadSpan } = await lib('substitution-unread');
const { backtickSpan } = await lib('backtick-span');
const walk = await lib('lead-command-walk');
const leads = await lib('command-leads');
const outside = await lib('lands-outside-repo');
const source = await lib('source-path');
const plan = await load('scripts/move-lines/plan.mjs');
const moveArgs = await load('scripts/move-lines/args.mjs');

const SHELLS = ['', 'bash', 'powershell', 'cmd'];
const each = (fn) => SHELLS.map(fn);
const indexes = (text, what) => [...text.matchAll(what)].map((m) => m.index);
const segmented = (s, shell) => {
  const out = seg.segments(s, { shell });
  return { parts: [...out], ambiguous: out.ambiguous, ambiguity: out.ambiguity, text: out.text };
};
const thrown = (fn) => { try { return fn(); } catch (error) { return { error: error.message }; } };
const LEADS = /^(?:git|rm|cp|mv|node|cargo|npm|del)$/;
const hits = {
  isLead: (name) => LEADS.test(name),
  hitsOf: (words, ctx) => [{ words, lead: ctx.lead, text: ctx.text, shell: ctx.shell }],
};

export default {
  lex: (s) => each((shell) => lexer.lex(s, { shell })),
  lexFlat: (s) => each((shell) => lexer.lex(s, { shell, flat: true })),
  lexBlind: (s) => lexer.lex(s, { blind: true }),
  redirection: (s) => indexes(s, /[|&]/g).map((i) => belongsToRedirection(s, i)),
  heredocDelimiter: (s) => indexes(s, /<</g).map((i) => spans.heredocDelimiter(s, i)),
  hereString: (s) => indexes(s, /@(?=['"][ \t]*\r?\n)/g).map((i) => spans.hereString(s, i)),
  holdsQuote: (s) => [...indexes(s, /\$\(/g).map((i) => spans.substitutionHoldsQuote(s, i, '\\')), ...indexes(s, /`/g).map((i) => spans.backtickHoldsQuote(s, i))],
  inertText: (s) => seg.inertText(s),
  segments: (s) => each((shell) => segmented(s, shell)),
  blindSegments: (s) => seg.blindSegments(s),
  tokens: (s) => seg.shellTokens(s),
  dequoted: (s) => seg.shellTokens(s).map(seg.dequoted),
  unquoteSpans: (s) => seg.unquoteSpans(s),
  args: (s) => seg.shellArgs(s),
  cdTarget: (s) => [seg.cdTarget(s), seg.toPath(s)],
  dataCommand: (s) => [data.isDataCommand(seg.shellArgs(s)), data.isInlineCode(seg.shellArgs(s)), data.isDataCommand(seg.shellTokens(s))],
  tempVariable: (s) => (/TEMP|TMP/i.test(s)
    ? seg.shellTokens(s).filter((t) => /TEMP|TMP/i.test(t)).map((t) => each((shell) => temp.expandTempVariable(seg.dequoted(t), { command: s, shell })))
    : []),
  commandCwd: (s, { repo: root }) => each((shell) => [cwd.commandCwd(s, root, { shell }), cwd.commandCwd(s, root, { shell, upto: 1 }), cwd.missingCd(s, 99, { start: root, shell })]),
  git: (s) => gitCommand(seg.shellTokens(s).slice(1)),
  commandName: (s) => [seg.shellArgs(s).map(lead.commandName), lead.fromCommandWord(s)],
  leadIndex: (s) => {
    const words = seg.shellArgs(s);
    return [lead.leadIndex(words, (name) => LEADS.test(name)), lead.commandWordIndex(words), lead.leadIndex(words, (name) => LEADS.test(name), { strict: true, operands: { timeout: { count: 1, flagReplaces: true } }, extraWrapper: /^ssh$/ })];
  },
  runnerTexts: (s) => {
    const [name = '', ...rest] = seg.shellTokens(s);
    return [runner.runnerTexts(lead.commandName(name), rest, { shell: 'bash' }), runner.runnerTexts(lead.commandName(name), rest, { blind: true }), runner.sshCall(rest)];
  },
  unread: (s) => unreadSpan(s),
  backtick: (s) => backtickSpan(s, 0),
  withoutRedirects: (s) => walk.withoutRedirects(s),
  commandTokens: (s) => [walk.commandTokens(s), walk.cleaned(walk.commandTokens(s))],
  substitutions: (s) => each((shell) => walk.substitutions(s, shell)),
  nested: (s) => ['bash', 'powershell'].map((shell) => [walk.nestedSegments(s, shell), walk.commandRuns(s, shell)]),
  groupBodies: (s) => each((shell) => walk.groupBodies(s, shell)),
  leadHits: (s) => ['bash', 'powershell'].map((shell) => walk.leadCommandHits(s, { shell }, hits)),
  commandLeads: (s) => leads.commandLeads(s),
  blanked: (s) => [leads.withoutDataArguments(s), leads.withoutDataSegmentArguments(s), leads.withoutInlineCode(s), leads.dataBlanked(s)],
  lands: (s, { repo: root }) => seg.shellArgs(s).map((t) => outside.landsOutsideRepo(t, root, root)),
  sourcePath: (s) => seg.shellTokens(s).map((t) => [source.isSourcePath(t), source.isTempPath(t), source.isGeneratedPath(t)]),
  splitLines: (s) => plan.splitLines(s),
  ranges: (s) => thrown(() => plan.parseRanges(s)),
  sortedDiff: (s) => plan.sortedDiff(s.split(' '), s.split('\n')),
  moveArgs: (s, { repo: root }) => thrown(() => moveArgs.parseMoveLinesArgs(seg.shellArgs(s).slice(1), root)),
};

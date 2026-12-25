// Share 2 of kit-shell (inert): the functions compared, each answering one case string.

import { pathToFileURL } from 'node:url';
import path from 'node:path';

const repo = path.resolve(import.meta.dirname, '../../../../..');
const load = (file) => import(pathToFileURL(path.join(repo, file)).href);
const lib = (name) => load(`hooks/lib/${name}.mjs`);

const { SHELL_CAPABLE } = await lib('shell-capable-code');
const { provenInert } = await lib('inert-code-body');
const subs = await lib('shell-substitutions');
const node = await lib('node-args');
const vars = await lib('shell-variables');
const spans = await lib('inert-spans');
const heredoc = await lib('heredoc-split');
const prose = await lib('prose-segments');
const { kitLed } = await lib('kit-led');
const { moveLinesCall } = await lib('move-lines-call');
const { isKitRuntimeScript } = await lib('kit-runtime-script');
const { ownQCall } = await lib('own-q-call');
const run = await lib('git-run-commands');
const { gitCallProblem } = await lib('git-call-policy');
const seg = await lib('shell-segments');

const SHELLS = ['', 'bash', 'powershell'];
const each = (fn) => SHELLS.map(fn);
const thrown = (fn) => { try { return fn(); } catch (error) { return { threw: error.constructor.name }; } };
const WRITE_WORD = /(?<![\w-])(?:rm|cp|mv|tee)(?![\w-])/;
const sorted = (map) => [...map].sort(([a], [b]) => (a < b ? -1 : 1));
const NAMES = /\$\{?([A-Za-z_]\w*)/g;

const variables = (s, shell) => {
  const parts = seg.segments(s, { shell });
  const assigned = vars.assignedValues(parts, shell);
  const preceding = vars.precedingValues(parts, shell);
  return parts.map((part, i) => ({
    assigned: sorted(assigned.get(part)),
    preceding: sorted(preceding.get(part)),
    expanded: [vars.expandVariables(part.text, assigned.get(part), shell), vars.expandVariables(part.text, preceding.get(part), shell)],
    why: [...part.text.matchAll(NAMES)].map((m) => [
      vars.writesTo(parts.text, m[1], shell),
      thrown(() => vars.whyUnresolved(parts, i, m[1], shell, assigned.get(part))),
    ]),
  }));
};

const argLists = (s) => [seg.shellArgs(s), seg.shellArgs(s).slice(1)];
const gitCalls = (s) => {
  const git = run.rawGitCall(s);
  if (!git) return null;
  return {
    git,
    run: [false, true].map((blind) => run.gitRunCommands(git, { blind })),
    problem: [[], ['A=1'], ['env', '-i'], ['CARGO_X=1']].map((lead) => gitCallProblem(git, { lead, raw: s, shell: 'bash' })),
    powershell: gitCallProblem(git, { raw: s, shell: 'powershell' }),
  };
};

export default {
  shellCapable: (s) => SHELL_CAPABLE.test(s),
  provenInert: (s) => ['python', 'node', 'any'].map((kind) => provenInert(s, kind)),
  substitutionList: (s) => each((shell) => {
    const found = subs.substitutions(s, { shell });
    return { found: [...found], unreadable: found.unreadable, unreadableAt: found.unreadableAt };
  }),
  substitutionEnd: (s) => [...s.matchAll(/`|\$\(/g)].map((m) => [subs.substitutionEnd(s, m.index, false), subs.substitutionEnd(s, m.index, true)]),
  nodeArgs: (s) => argLists(s).map((args) => ({
    inline: args.map(node.isNodeInlineFlag),
    loaded: node.nodeLoadedModules(args),
    path: node.nodeScriptPath(args),
    name: node.nodeScriptName(args),
    tests: node.nodeTestFiles(args),
  })),
  variables: (s) => each((shell) => variables(s, shell)),
  bashAssignments: (s) => vars.bashAssignments(s),
  inertSpans: (s) => each((shell) => {
    const inert = spans.inertSpans(s, { shell });
    return [inert, spans.kitProseSpans(s, { shell }), spans.pipesOnlyIntoReaders(s, { shell }), spans.blankSpans(s, inert)];
  }),
  heredocs: (s) => each((shell) => {
    const split = heredoc.splitHeredocs(s, { shell });
    return [split, heredoc.namesInterpreter(s, { shell })];
  }),
  mentions: (s) => [...s.matchAll(heredoc.INTERPRETER_MENTION)].map((m) => [m.index, m.index + m[0].length]),
  maskProse: (s) => ['bash', 'powershell'].map((shell) => prose.maskKitProse(s, repo, shell, WRITE_WORD)),
  kitLed: (s) => kitLed(s, repo),
  moveLines: (s) => moveLinesCall(s, repo),
  runtimeScript: (s) => seg.shellArgs(s).map((word) => isKitRuntimeScript(word, repo)),
  ownQ: (s) => seg.shellArgs(s).map((word) => ownQCall(s, word, repo)),
  gitCalls,
};

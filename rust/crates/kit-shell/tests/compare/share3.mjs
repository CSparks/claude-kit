// Share 3 of kit-shell: the functions compared, each answering one case string. The strings are data and never run.

import path from 'node:path';
import { pathToFileURL } from 'node:url';

const root = path.resolve(import.meta.dirname, '../../../../..');
const lib = (name) => import(pathToFileURL(path.join(root, `hooks/lib/${name}.mjs`)).href);

const { printsOnly } = await lib('blind-printer');
const { parameterOf } = await lib('powershell-parameter');
const { runsCode } = await lib('powershell-runs-code');
const { fromCommandWordOn } = await lib('command-word');
const { maskFileNames } = await lib('file-name-words');
const { substitutionBodies, heredocSubstitutions } = await lib('printer-substitutions');
const { launcherProblem } = await lib('builds-run-args');
const { commandTokens } = await lib('lead-command-walk');
const { copyTargets, expandBraces, tokenize } = await lib('shell-copy-target');
const { touchTargets } = await lib('touch-target');
const { touchPlaceKnown } = await lib('touch-place');
const { patchTargets, appliesPatch, patchApplyHits } = await lib('patch-apply');
const { discardsBlind, discardHits } = await lib('git-discards');
const { redirectTargets } = await lib('redirect-targets');
const { copyVariable, copyVariableAdvice } = await lib('copy-variable');
const { leaderValues, resolveLeader } = await lib('variable-leader');
const { assignedValues } = await lib('shell-variables');
const { segments } = await lib('shell-segments');
const { words } = await lib('shell-lexer');
const { feedsCode } = await lib('code-fed-hits');

const SHELLS = ['bash', 'powershell', ''];
const TOOLS = ['cp', 'mv', 'Copy-Item', 'Move-Item', 'install'];

const wordsIn = (text) => words(text, { blind: true }).map((word) => ({ w: word.raw, at: word.start }));
const perShell = (fn) => (s) => SHELLS.map(fn(s));

// A policy that accepts every path but the ones naming `skip`, and reads no script.
const context = (raw, shell) => ({
  raw,
  shell,
  cwd: root,
  vars: new Map(),
  hit: (p) => (p.includes('skip') ? null : { path: p }),
  readScript: () => '',
  removals: { sweep: ({ verb, path: where, what, always = false }) => ({ sweep: verb, path: where, what, always }) },
});

export default {
  printsOnly: (s) => printsOnly(s),
  parameterOf: (s) => s.split(/\s+/).map(parameterOf),
  runsCode: (s) => runsCode(s),
  fromCommandWordOn: (s) => fromCommandWordOn(wordsIn(s), s).map((w) => w.at),
  maskFileNames: (s) => maskFileNames(s),
  substitutionBodies: (s) => [substitutionBodies(s), heredocSubstitutions(s)],
  launcherProblem: (s) => launcherProblem(commandTokens(s), root),
  expandBraces: (s) => expandBraces(s),
  tokenize: (s) => [false, true].map((ps) => {
    const { tokens, open } = tokenize(s, ps);
    return [open, tokens.map((t) => [t.v, t.quoted, t.impure, Boolean(t.glob), Boolean(t.other)])];
  }),
  copyTargets: (s) => TOOLS.map((tool) => {
    const { proven, writes } = copyTargets(tool, s.replace(/^\s*[\w-]+\s+/, ''));
    const p = proven && [proven.sources, proven.destination, proven.landings, proven.under, proven.recursive, proven.directory ?? null];
    return [p, writes];
  }),
  touchTargets: (s) => [false, true].map((ps) => {
    const found = touchTargets(s, ps);
    return found && [found.files, found.noCreate];
  }),
  touchPlaceKnown: (s) => {
    const parts = [...segments(s, { shell: 'bash' })];
    return parts.map((_, i) => touchPlaceKnown(parts, i, s, root));
  },
  patchTargets: (s) => [patchTargets(s, 0), patchTargets(s, 1), patchTargets(s, -1), patchTargets(s, NaN)],
  appliesPatch: (s) => appliesPatch(s),
  patchApplyHits: perShell((s) => (shell) => patchApplyHits(s, context(s, shell)).map((h) => h.path)),
  discardsBlind: (s) => discardsBlind(s),
  discardHits: perShell((s) => (shell) => discardHits(s, context(s, shell))),
  redirectTargets: (s) => ['bash', 'powershell', ''].flatMap((shell) => [false, true].map((q) => redirectTargets(s, q, shell))),
  copyVariable: (s) => ['bash', 'powershell'].map((shell) => {
    const parts = segments(s, { shell });
    const visible = assignedValues(parts, shell);
    return [...parts].map((seg, i) => {
      const found = copyVariable('cp', seg.text.replace(/^\s*[\w-]+\s+/, ''), parts, i, visible.get(seg), shell);
      return [found && [found.operand, found.name, found.reason], copyVariableAdvice(found, shell)];
    });
  }),
  leaders: (s) => ['bash', ''].map((shell) => {
    const parts = segments(s, { shell });
    const values = leaderValues(parts, shell);
    return [...parts].map((seg) => resolveLeader(seg.text, values.get(seg)));
  }),
  feedsCode: perShell((s) => (shell) => feedsCode(s, shell, s)),
};

// Share 5 of kit-shell: the functions compared, each answering one case string.

import { pathToFileURL } from 'node:url';
import path from 'node:path';

const repo = path.resolve(import.meta.dirname, '../../../../..');
const lib = (name) => import(pathToFileURL(path.join(repo, `hooks/lib/${name}.mjs`)).href);

const { shellTokens } = await lib('shell-segments');
const { lex } = await lib('shell-lexer');
const { heredocAfter } = await lib('heredoc');
const { withoutRedirects } = await lib('redirect-operands');
const { searchPaths } = await lib('search-targets');
const store = await lib('store-search');
const shape = await lib('search-shape');
const { identicalRenameTargets } = await lib('identical-renames');
const { tempArgvProven } = await lib('temp-argv-writes');
const { redirectedFiles } = await lib('redirect-writes');
const { deleteGuidance } = await lib('delete-guidance');

const { fedWriteTrigger } = await lib('fed-code-writes');
const { givenWriteTrigger } = await lib('given-code-writes');
const { shellSourceWrites, isSourcePath } = await lib('shell-source-write');
const { isInertCommand, leaderOf } = await lib('inert-command');
const { resolvedSegments, unresolvedTargetNote } = await lib('search-outside');
const { segments } = await lib('shell-segments');
const { hitPathResolver } = await lib('hit-path-variables');

const SHELLS = ['', 'bash', 'powershell', 'cmd'];
const isSource = (p) => Boolean(isSourcePath(p));
const GUIDANCE = 'guidance|';

const VERBS = ['', 'git restore', 'git stash', 'git stash push', 'git config', 'git pull --autostash', 'git clean', 'git rm', 'git rebase'];

// `guidance|<refusal>` is answered for every verb, thread and holder list.
const guidance = (input) => {
  if (!input.startsWith(GUIDANCE)) return null;
  const refusal = input.slice(GUIDANCE.length);
  return VERBS.flatMap((verb) => [true, false].flatMap((mainThread) => ['', 'a,b'].map((holders) => deleteGuidance(refusal, {
    path: 'src/a.rs', cwd: repo, operand: '$F', verb, what: holders, mainThread, holders: holders ? holders.split(',') : [],
  }))));
};

export default {
  heredocAfter: (s) => heredocAfter(s, 0),
  withoutRedirects: (s) => withoutRedirects(shellTokens(s)),
  searchPaths: (s) => [searchPaths(shellTokens(s)), searchPaths(shellTokens(s), { git: true })],
  fileOperands: (s) => {
    const [tool = '', ...rest] = shellTokens(s);
    return [store.fileOperands(tool, rest), store.isPatternSearch(tool, rest), store.itemEquivalent(s, 'q.mjs')];
  },
  classifyCalls: (s) => [
    shape.classifyCalls('Bash', { command: s }),
    shape.classifyCalls('Grep', { pattern: s, path: s }),
    shape.classifyCalls('Glob', { pattern: s }),
  ],
  identicalRenameTargets: (s) => [...identicalRenameTargets(s.replaceAll('\n', '\0'))],
  tempArgvProven: (s) => lex(s.trim(), { shell: 'bash' }).tokens
    .filter((t) => t.kind === 'word' && t.raw.startsWith("'"))
    .map((t) => tempArgvProven(s, t)),
  redirectedFiles: (s) => SHELLS.map((shell) => redirectedFiles(s, { start: repo, shell })),
  deleteGuidance: guidance,
  fedWriteTrigger: (s) => SHELLS.map((shell) => fedWriteTrigger(s, { shell, isSource })),
  givenWriteTrigger: (s) => SHELLS.map((shell) => givenWriteTrigger(s, { shell, isSource })),
  shellSourceWrites: (s) => ['bash', 'powershell'].map((shell) => shellSourceWrites(s, { shell })),
  isInertCommand: (s) => ['bash', 'powershell'].map((shell) => isInertCommand(s, { root: repo, shell })),
  leaderOf: (s) => leaderOf(s),
  resolvedSegments: (s) => [...resolvedSegments(segments(s, { shell: 'bash' }), 'bash').values()],
  unresolvedTargetNote: (s) => unresolvedTargetNote(shellTokens(s)),
  hitPath: (s) => shellSourceWrites(s, { shell: 'bash' }).map(hitPathResolver(s, 'bash')),
};

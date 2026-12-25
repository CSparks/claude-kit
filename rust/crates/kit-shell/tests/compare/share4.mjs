// Share 4 of kit-shell (hits): the functions compared, each answering one case string. The pairs where Rust is meant to
// answer otherwise are listed in differences_share4.json.

import path from 'node:path';
import { pathToFileURL } from 'node:url';

const repo = path.resolve(import.meta.dirname, '../../../../..');
const lib = (name) => import(pathToFileURL(path.join(repo, `hooks/lib/${name}.mjs`)).href);

const scan = await lib('shell-write-scan');
const installs = await lib('package-install');
const owner = await lib('install-owner');
const { maskSshRemote } = await lib('ssh-remote-mask');
const { maskTestPattern } = await lib('test-pattern-mask');
const { maskPrintedStrings } = await lib('printed-strings');
const { deleteOperandText } = await lib('delete-operands');
const { pathOperands } = await lib('quoted-operands');
const { inertArgumentFunctions } = await lib('inert-argument-functions');
const inPlace = await lib('in-place-edit');
const { shellInvocation } = await lib('shell-invocation');
const { gitCalls, commitCall } = await lib('git-calls');
const { writeCallTargets } = await lib('shell-write-target');
const { mergeFileHits } = await lib('merge-file-hits');

const SHELLS = ['', 'bash', 'powershell'];
const each = (fn) => SHELLS.map(fn);
const split = (s) => s.split(/\s+/).filter(Boolean);
const hit = (p) => ({ path: p });
const codeHit = (code) => (scan.FS_WRITE.test(code) ? { code } : null);
const gate = {
  hit, codeHit, readScript: () => '', exemptByDestination: true, cwd: repo,
  ambiguous: (ambiguity) => ({ ambiguous: ambiguity }),
  removals: {
    unresolved: (operand) => ({ unresolved: operand }),
    sweep: ({ verb, path: at, what, always }) => ({ sweep: what, verb, path: at, always: Boolean(always) }),
  },
};
const plain = { hit, codeHit, readScript: () => '', judgeMoveSources: true, cwd: repo };
const call = (found) => found && {
  sub: found.sub, args: found.args, options: found.options, dir: found.dir,
  explicitDir: Boolean(found.explicitDir), unparsed: Boolean(found.unparsed),
};

export default {
  scan: (s) => each((shell) => scan.scanAllShellWrites(s, { ...gate, shell })),
  scanPlain: (s) => each((shell) => scan.scanAllShellWrites(s, { ...plain, shell })),
  writeTargets: (s) => writeCallTargets(s),
  leadsNoInstall: (s) => each((shell) => installs.leadsNoInstall(s, shell)),
  blankArgument: (s) => installs.blankArgumentInstall(s),
  blankSegment: (s) => each((shell) => installs.blankSegmentInstalls(s, shell)),
  unowned: (s) => owner.unownedInstalls(split(s)),
  sshMask: (s) => maskSshRemote(s),
  testPattern: (s) => each((shell) => maskTestPattern(s, shell)),
  printed: (s) => each((shell) => maskPrintedStrings(s, shell)),
  deleteText: (s) => each((shell) => deleteOperandText(s, shell)),
  operands: (s) => each((shell) => pathOperands(s, split(s), shell)),
  inertFunctions: (s) => [...inertArgumentFunctions(s)].sort(),
  inPlace: (s) => [
    ...['sed', 'perl', 'awk'].map((tool) => inPlace.editsInPlace(tool, split(s), s)),
    inPlace.awkInPlaceText(s),
  ],
  invocation: (s) => shellInvocation(split(s)),
  gitCalls: (s) => each((shell) => gitCalls(s, { shell, cwd: repo }).map(call)),
  commitCall: (s) => each((shell) => call(commitCall(s, { shell, cwd: repo }))),
  mergeFile: (s) => mergeFileHits(s, { hit, ambiguous: (ambiguity) => ({ ambiguous: ambiguity }) }),
};

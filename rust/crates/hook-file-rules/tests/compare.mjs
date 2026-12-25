// What the JavaScript answers on every command string of the branch, tree-delete, legacy-freeze and python gate tests,
// and on the probe lines below, for compare.rs. Command strings are data; none is run.
// Usage: node compare.mjs <kit root> <fixture root>   (prints one JSON object)

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const [kit, fixture] = process.argv.slice(2);
const load = (rel) => import(pathToFileURL(join(kit, rel)).href);
const { classifyGitSegment, tokenize } = await load('hooks/legacy/lib/branch-ops.mjs');
const { treeDeleteTargets } = await load('hooks/legacy/lib/tree-delete.mjs');
const { pythonStdinCommand } = await load('hooks/legacy/lib/python-stdin.mjs');
const { hookFile } = await load('hooks/legacy/lib/hook-file.mjs');
const { segments } = await load('hooks/lib/shell-segments.mjs');
const { hiddenBehindQuotes } = await load('hooks/hidden-command-cases.mjs');

const TESTS = ['branch-guard', 'tree-delete-gate', 'legacy-freeze-gate', 'python-stdin-gate'];
const PROBES = [
  'git checkout -t origin/x', 'git checkout --track origin/x', 'git checkout -bnew', 'git checkout --orphan=x',
  'git checkout -b x --', 'git checkout feature --', 'git stash branch x', 'git checkout -- src/a.rs', 'git switch -',
  'git -C sub branch new', 'git clone -b main url dest', 'git worktree add ../w', 'cd src && git branch -m a b',
  'sudo rm -rf src', 'timeout 5 rm -r src', 'if true; then rm src/a.rs; fi', 'rm -rf \\target/../src/a.rs',
  'cd src && rm a.rs', 'Remove-Item -Recurse -Force assets\\tmp', 'del src\\*.rs', 'rm /c/elsewhere/x',
  ...hiddenBehindQuotes('rm -rf src/a.rs'), ...hiddenBehindQuotes('git branch new'),
];

const LITERAL = /'(?:\\.|[^'\\\n])*'|"(?:\\.|[^"\\\n])*"|`(?:\\.|[^`\\])*`/g;
// A test's interpolated path or branch name stands as one plain word; nothing inside a template is evaluated.
const INTERPOLATION = /\$\{[^}]*\}/g;
const WANTED = /\b(?:git|rm|rmdir|del|erase|unlink|remove-item|ri|python|python3|py)\b/i;

function literals(name) {
  const source = readFileSync(hookFile(`${name}.test.mjs`), 'utf8');
  return (source.match(LITERAL) || []).flatMap((text) => {
    try {
      const plain = text.startsWith('`') ? text.replace(INTERPOLATION, 'main') : text;
      const value = new Function(`return ${plain};`)();
      return WANTED.test(value) ? [value] : [];
    } catch {
      return [];
    }
  });
}

const DEFAULTS = (name) => name === 'main' || name === 'master';
const MODES = {
  none: { isBranch: () => false, isDefault: DEFAULTS },
  branch: { isBranch: () => true, isDefault: DEFAULTS },
};
const GIT_CALL = /^(?:[A-Za-z_][A-Za-z0-9_]*=\S*\s+)*git(?:\.exe)?\s+(.+)/s;

function branchVerdicts(command, shell, lookups) {
  return segments(command, { shell }).map((s) => s.text.trim()).filter(Boolean).flatMap((seg) => {
    const m = seg.match(GIT_CALL);
    if (!m) return [];
    const verdict = classifyGitSegment(tokenize(m[1], shell), lookups);
    if (verdict.flip) return [`flip ${verdict.flip}`];
    if (verdict.clone) return [`clone ${verdict.clone.src} ${verdict.clone.dest}`];
    return [''];
  });
}

const commands = [...new Set([...TESTS.flatMap(literals), ...PROBES])];
const out = commands.map((command) => ({
  command,
  shells: ['bash', 'powershell', ''].map((shell) => ({
    shell,
    none: branchVerdicts(command, shell, MODES.none),
    branch: branchVerdicts(command, shell, MODES.branch),
    deletes: treeDeleteTargets(command, fixture, fixture, shell),
  })),
  python: pythonStdinCommand(command, { isStub: () => false, platform: 'win32' })?.reason ?? '',
}));
process.stdout.write(JSON.stringify(out));

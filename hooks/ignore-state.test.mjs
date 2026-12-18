// ignore-state.mjs (KIT-T1160, KIT-T1948): the rule files it reads are found without walking the untracked build trees: tracked and
// untracked ones by name, self-ignoring ones from the ignored list. Run: node hooks/ignore-state.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { cleanup, git, identify, reporter, repo } from './test-harness.mjs';
import { captureIgnore, ignoreSnapshot, newIgnoredSources } from './lib/ignore-state.mjs';

const { ok, done } = reporter('ignore-state');
const put = (root, rel, text) => {
  mkdirSync(join(root, rel, '..'), { recursive: true });
  writeFileSync(join(root, rel), text);
};

try {
  const d = identify(repo());
  put(d, '.gitignore', 'build/\n');
  put(d, 'tracked/.gitignore', '*.tmp\n');
  put(d, 'src/a.mjs', 'export const a = 1;\n');
  git(['add', '-A'], d);
  git(['commit', '-q', '-m', 'seed'], d);
  put(d, 'fresh/.gitignore', '*.log\n');
  put(d, '.venv/.gitignore', '*\n');
  put(d, '.venv/lib/x.py', 'x = 1\n');
  put(d, 'build/out/deep/.gitignore', '*.o\n');
  put(d, 'build/out/obj.o', 'o\n');

  const { rules } = captureIgnore(d);
  const names = Object.keys(rules);
  const named = (rel) => names.some((k) => k.endsWith(`/${rel.toLowerCase()}`) || k.endsWith(`/${rel}`));
  ok('a tracked rule file is read', named('tracked/.gitignore') && named('.gitignore'));
  ok('an untracked rule file that is not ignored is read', named('fresh/.gitignore'));
  ok('a rule file that ignores itself (a venv\'s) is read from the ignored list', named('.venv/.gitignore'));
  ok('a rule file deep inside an ignored build folder is not walked to', !named('build/out/deep/.gitignore'));

  const before = ignoreSnapshot(d);
  put(d, 'src/hidden.mjs', 'export const h = 1;\n');
  put(d, 'src/.gitignore', 'hidden.mjs\n');
  ok('a source file a new rule file hides after the snapshot is found', newIgnoredSources(d, before).includes('src/hidden.mjs'));
} finally {
  cleanup();
}
done();

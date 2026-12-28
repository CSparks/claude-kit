// repo-fs answers what `git rev-parse --show-toplevel` and `HEAD` answer, with no git process (KIT-T2254).
// Run: node hooks/repo-fs.test.mjs
import { execFileSync } from 'node:child_process';
import './lib/under-test.mjs';
import { mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { headCommit, repoTop } from './lib/repo-fs.mjs';

let failed = 0;
const ok = (name, pass, detail = '') => {
  console.log(`${pass ? 'PASS' : 'FAIL'} ${name}${pass ? '' : ` :: ${detail}`}`);
  if (!pass) failed++;
};
const git = (cwd, ...args) => execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
const gitSays = (cwd, ...args) => {
  try { return git(cwd, ...args); } catch { return ''; }
};

const base = realpathSync.native(mkdtempSync(join(tmpdir(), 'repo-fs-')));
const init = (dir) => {
  mkdirSync(dir, { recursive: true });
  git(dir, 'init', '-q', '-b', 'main');
  git(dir, 'config', 'user.email', 't@t');
  git(dir, 'config', 'user.name', 't');
  return dir;
};
const commit = (dir, name) => {
  writeFileSync(join(dir, name), `${name}\n`);
  git(dir, 'add', name);
  git(dir, 'commit', '-q', '-m', name);
};

const repo = init(join(base, 'Repo'));
mkdirSync(join(repo, 'a', 'b'), { recursive: true });
const sub = init(join(base, 'lib'));
commit(sub, 'lib.txt');
const plain = join(base, 'plain');
mkdirSync(plain);

ok('a repo with no commit has no HEAD commit', headCommit(repoTop(repo)) === '', headCommit(repoTop(repo)));
commit(repo, 'one.txt');
git(repo, '-c', 'protocol.file.allow=always', 'submodule', 'add', '-q', sub, 'vendor');
git(repo, 'commit', '-q', '-m', 'sub');
symlinkSync(join(repo, 'a'), join(base, 'link'), 'junction');
writeFileSync(join(repo, 'file.txt'), 'x');

const places = {
  root: repo,
  nested: join(repo, 'a', 'b'),
  'other letter case': join(base, 'repo', 'A'),
  'through a junction': join(base, 'link', 'b'),
  submodule: join(repo, 'vendor'),
  'outside any repo': plain,
  'a folder that is not there': join(repo, 'gone'),
  'a file': join(repo, 'file.txt'),
};
for (const [name, dir] of Object.entries(places)) {
  const git_ = gitSays(dir, 'rev-parse', '--show-toplevel');
  ok(`${name}: the same top as git`, repoTop(dir) === git_, `${repoTop(dir)} / git ${git_}`);
}
ok('inside .git is left to git', repoTop(join(repo, '.git')) === null);
mkdirSync(join(repo, 'a', '.git'));
ok('a .git folder with no HEAD is left to git', repoTop(join(repo, 'a')) === null, String(repoTop(join(repo, 'a'))));
rmSync(join(repo, 'a', '.git'), { recursive: true });
process.env.GIT_DIR = join(repo, '.git');
ok('with GIT_DIR set git is asked', repoTop(repo) === null);
delete process.env.GIT_DIR;

const head = (dir) => ok(`HEAD of ${dir.slice(base.length)} is what git says`, headCommit(repoTop(dir)) === git(dir, 'rev-parse', 'HEAD'), headCommit(repoTop(dir)));
head(repo);
head(join(repo, 'vendor'));
git(repo, 'pack-refs', '--all');
head(repo);
git(repo, 'checkout', '-q', '--detach');
head(repo);

rmSync(base, { recursive: true, force: true });
console.log(failed ? `${failed} FAILED` : 'all passed');
process.exit(failed ? 1 : 0);

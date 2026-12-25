// repo-config-check (KIT-T2036, KIT-T2052): the allowlist that decides whether a git config file can name a program git would run.
// Table-driven: plain keys pass, every key that can run a program (and an include, a continuation, a stray line) is refused.
// Run: node hooks/repo-config-check.test.mjs

import { reporter } from '../test-harness.mjs';
import { inertConfig } from './lib/framework-drift/repo-config-check.mjs';

const { ok, done } = reporter('repo-config-check');

const INERT = [
  '[core]\n\trepositoryformatversion = 0\n\tfilemode = false\n\tworktree = ../../../rapid-game\n\thooksPath = .githooks\n[remote "origin"]\n\turl = git@github.com:x/y.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n[branch "main"]\n\tremote = origin\n\tmerge = refs/heads/main\n',
  '[branch "main"]\n\tvscode-merge-base = origin/main\n',
  '# a comment\n\n[user]\n\tname = t\n\temail = t@t\n[core] bare = false\n',
  '',
];
const COMMAND_VALUED = [
  '[core]\n\tpager = less',
  '[core]\n\tfsmonitor = x',
  '[core]\n\tsshCommand = ssh -i key',
  '[core]\n\teditor = vim',
  '[alias]\n\tst = !sh',
  '[filter "lfs"]\n\tclean = git-lfs clean',
  '[diff "x"]\n\ttextconv = cat',
  '[diff]\n\texternal = prog',
  '[merge "x"]\n\tdriver = prog',
  '[include]\n\tpath = other',
  '[includeIf "gitdir:~/"]\n\tpath = other',
  '[submodule "a"]\n\tupdate = !prog',
  '[remote "origin"]\n\tvcs = prog',
  '[credential]\n\thelper = store',
  '[core]\n\tbare = false \\\n\tfsmonitor = x',
  '[core]\n\tnot a key line',
  'orphan = 1',
];
for (const text of INERT) ok(`plain config passes: ${JSON.stringify(text.slice(0, 40))}`, inertConfig(text));
for (const text of COMMAND_VALUED) ok(`config that can name a program is refused: ${JSON.stringify(text.slice(0, 40))}`, !inertConfig(text));

done();

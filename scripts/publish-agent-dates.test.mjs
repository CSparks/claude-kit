// The list a publish writes: each agent definition and when it was first committed. Run: node scripts/publish-agent-dates.test.mjs
import { execFileSync } from 'node:child_process';
import '../hooks/lib/under-test.mjs';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { AGENT_DATES_FILE, writeAgentDates } from './publish-agent-dates.mjs';

const FIRST = 1700000000;
const LATER = 1800000000;
const dir = mkdtempSync(join(tmpdir(), 'kit-agent-dates-'));
const git = (at, ...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', '-c', 'commit.gpgsign=false', ...args], {
  cwd: dir, env: { ...process.env, GIT_AUTHOR_DATE: `${at} +0000`, GIT_COMMITTER_DATE: `${at} +0000` }, stdio: 'pipe',
});
const commit = (at, path, text) => {
  writeFileSync(join(dir, path), text);
  git(at, 'add', '-A');
  git(at, 'commit', '-qm', path);
};

try {
  mkdirSync(join(dir, 'agents'));
  git(FIRST, 'init', '-q');
  commit(FIRST, 'agents/old.md', 'one');
  git(FIRST, 'rm', '-q', 'agents/old.md');
  git(FIRST, 'commit', '-qm', 'gone');
  mkdirSync(join(dir, 'agents'), { recursive: true });
  commit(LATER, 'agents/old.md', 'two');
  commit(LATER, 'agents/new.md', 'three');
  writeAgentDates(dir, dir);
  const written = JSON.parse(readFileSync(join(dir, AGENT_DATES_FILE), 'utf8'));
  const passed = written.old === FIRST && written.new === LATER;
  console.log(passed ? 'publish-agent-dates: 1 passed, 0 failed' : `FAIL ${JSON.stringify(written)}`);
  process.exitCode = passed ? 0 : 1;
} finally {
  rmSync(dir, { recursive: true, force: true });
}

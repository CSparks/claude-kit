// refused-draft and private-dir (KIT-T1875): kit state another local user must not plant into lives in a folder only this user
// can write. A link at the target file path is never written through; a state folder that is a link (or, on POSIX, writable
// by group or others) is passed over for ~/.claude/claude-kit-state; a draft folder that is a link is not used; a kept
// questionnaire summary is read only from a regular file there. Windows has no mode bits, so the loose-permission case runs
// on POSIX only and says so.
// Run: node hooks/refused-draft.test.mjs

import { chmodSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, reporter, tmpDir } from './test-harness.mjs';
import { privateDir, writeExclusive } from './lib/private-dir.mjs';
import { DRAFT_FOLDER, saveRefusedDraft } from './lib/refused-draft.mjs';
import { draftSummary, recordSummary } from './lib/summary-drafts.mjs';

const { ok, done } = reporter('refused-draft');
const VICTIM_TEXT = 'do not overwrite\n';
const POSIX = typeof process.getuid === 'function';
const LOOSE_MODE = 0o777;

// A file link needs a privilege on Windows that a junction (a directory link) does not.
function plant(target, at, type) {
  try { symlinkSync(target, at, type); return true; } catch { return false; }
}
const slash = (p) => p.replace(/\\/g, '/');

try {
  const home = tmpDir('refused-draft-home-');
  process.env.HOME = home;
  process.env.USERPROFILE = home;
  const homeBase = slash(join(home, '.claude', 'claude-kit-state'));

  const state = tmpDir('refused-draft-state-');
  process.env.CLAUDE_KIT_TURN_STATE = state;
  const saved = saveRefusedDraft('agent', { prompt: 'x' }, 'toolu_1');
  ok('a draft lands in the state folder when it is safe', saved.startsWith(slash(state)) && JSON.parse(readFileSync(saved, 'utf8')).prompt === 'x', saved);
  ok('two refusals of one call get two files', saveRefusedDraft('agent', { prompt: 'y' }, 'toolu_1') !== saved);

  const outside = tmpDir('refused-draft-victim-');
  const victim = join(outside, 'victim.txt');
  writeFileSync(victim, VICTIM_TEXT);
  const dir = privateDir(DRAFT_FOLDER);
  const fileTrap = join(dir, 'trap-file.json');
  if (plant(victim, fileTrap, 'file')) ok('a file link planted at the target path is not written through', writeExclusive(fileTrap, 'attack\n') === false && readFileSync(victim, 'utf8') === VICTIM_TEXT);
  else ok('SKIPPED file link (no symlink privilege on this machine); the junction case below covers a link at the path', true);
  const dirTrap = join(dir, 'trap-dir.json');
  ok('a junction planted at the target path is not written through', plant(outside, dirTrap, 'junction') && writeExclusive(dirTrap, 'attack\n') === false && readdirSync(outside).join() === 'victim.txt');

  const linkedState = join(tmpDir('refused-draft-linked-'), 'state');
  const elsewhere = tmpDir('refused-draft-elsewhere-');
  ok('a state folder that is a link is passed over for the home folder', plant(elsewhere, linkedState, 'junction') && ((process.env.CLAUDE_KIT_TURN_STATE = linkedState), slash(saveRefusedDraft('agent', { prompt: 'z' }, 'toolu_2')).startsWith(homeBase)) && readdirSync(elsewhere).length === 0);

  const leafLinked = tmpDir('refused-draft-leaf-');
  process.env.CLAUDE_KIT_TURN_STATE = leafLinked;
  ok('a draft folder that is a link is not used, and nothing is written into its target', plant(elsewhere, join(leafLinked, DRAFT_FOLDER), 'junction') && privateDir(DRAFT_FOLDER) === '' && saveRefusedDraft('agent', { prompt: 'w' }, 'toolu_3') === '' && readdirSync(elsewhere).length === 0);

  if (POSIX) {
    const loose = tmpDir('refused-draft-loose-');
    chmodSync(loose, LOOSE_MODE);
    process.env.CLAUDE_KIT_TURN_STATE = loose;
    ok('a state folder writable by group or others is passed over for the home folder', slash(privateDir(DRAFT_FOLDER)).startsWith(homeBase) && !existsSync(join(loose, DRAFT_FOLDER)));
  } else ok('SKIPPED loose-permission parent: Windows has no mode bits (the link and directory checks run instead)', true);

  process.env.CLAUDE_KIT_TURN_STATE = tmpDir('refused-draft-summary-');
  const questions = [{ question: 'Which overlay?', options: [{ label: '(Recommended) Impostors' }, { label: 'Full detail' }] }];
  ok('a kept summary is read back from the private folder', recordSummary(questions, 'the plain summary text') && draftSummary(questions) === 'the plain summary text');
  const summaries = privateDir('question-summaries');
  const entry = readdirSync(summaries).find((n) => n.endsWith('.json'));
  rmSync(join(summaries, entry));
  mkdirSync(join(outside, 'planted'), { recursive: true });
  const replaced = plant(join(outside, 'planted'), join(summaries, entry), 'junction');
  ok('a summary entry replaced by a link is never read', replaced && draftSummary(questions) === '');
} finally {
  cleanup();
}
done();

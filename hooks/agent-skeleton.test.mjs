// agent-skeleton (KIT-T1875): a refused dispatch names the dry run of a saved copy of itself, and `q gates agent --draft`
// prints a SKELETON of the tags each failing check needs, read from TOKENS. A brief warning (compile state, RG_UNATTENDED)
// on a call let through reaches the model as additionalContext; the dry run writes no draft file.
// Run: node hooks/agent-skeleton.test.mjs

import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { TMP_REG, cleanup, git, hook, identify, project, reporter, tmpDir } from './test-harness.mjs';
import { spawnSync } from 'node:child_process';
import { FRESH_KIT, HOOK, makeRepo } from './dispatch-guard-harness.mjs';
import { TOKENS } from './lib/gate-tokens.mjs';
import { checkIdsOf, skeletonLines } from './lib/agent-skeleton.mjs';
import { runGates } from '../scripts/q-gates.mjs';

const { ok, done } = reporter('agent-skeleton');
const REFUSED = 2;
const MINUTE_MS = 60000;
const DRAFTS = join(tmpdir(), 'claude-kit-drafts');
const footer = (id) => `To exclude from this check (id: ${id}) — add ONE:`;

const env = { CLAUDE_KIT_REGISTRY: TMP_REG, CLAUDE_KIT_BUG_STORE: project('BUG'), CLAUDE_KIT_LADDER_ROOT: FRESH_KIT, CLAUDE_KIT_ALLOW_FABLE: '', CLAUDE_KIT_TURN_STATE: tmpDir('skel-state-') };
Object.assign(process.env, env);

const capture = async (args, cwd) => {
  let out = '';
  let err = '';
  const code = await runGates(args, { root: cwd, cwd, out: { write: (s) => { out += s; } }, err: { write: (s) => { err += s; } } });
  return { code, out, err };
};

try {
  ok('checkIdsOf reads every exclusion footer once, in order', checkIdsOf(`${footer('rulings-checked')}\n${footer('framework-checked')}\n${footer('rulings-checked')}`).join(',') === 'rulings-checked,framework-checked');
  const lines = skeletonLines({ texts: [`BLOCKED: x\n${footer('rulings-checked')}`, `BLOCKED: y\n${footer('framework-checked')}`, 'NOTE: 1 other writer(s) are live in this checkout and this brief says nothing about the compile state (KIT-T1510)'] });
  ok('the skeleton gives the TOKENS form of each failing tag check', lines.some((l) => l.includes(TOKENS.rulingsChecked.form)) && lines.some((l) => l.includes(TOKENS.frameworkChecked.form)), lines.join('\n'));
  ok('the skeleton turns the compile-state warning into the sentence the brief needs', lines.some((l) => /dispatch-compile-state: End the turn with the crates you edited compiling/.test(l)));
  ok('a game-run warning becomes the RG_UNATTENDED sentence', skeletonLines({ texts: ['NOTE: this brief orders a game run ("launch check") without naming RG_UNATTENDED'] }).some((l) => /RG_UNATTENDED=1 on every game run/.test(l)));
  ok('a known difficulty tag replaces the generic form', skeletonLines({ texts: [footer('dispatch-difficulty')], difficultyTag: '[difficulty: hard; x]' }).some((l) => l.includes('[difficulty: hard; x]')));
  ok('nothing missing prints no skeleton', skeletonLines({ texts: ['PASS'] }).length === 0);

  const repo = identify(project('SKEL'));
  writeFileSync(join(repo, 'a.txt'), 'one\n');
  git(['add', '-A'], repo);
  git(['commit', '-qm', 'base'], repo);
  const dir = tmpDir('skel-tx-');
  const tx = join(dir, 'session-skel.jsonl');
  const at = new Date(Date.now() - MINUTE_MS).toISOString();
  writeFileSync(tx, `${JSON.stringify({ type: 'user', timestamp: at, message: { role: 'user', content: 'Review the houses.' } })}\n${JSON.stringify({ type: 'assistant', timestamp: at, message: { role: 'assistant', model: 'claude-sonnet-5-5', content: [{ type: 'text', text: 'On it.' }] } })}\n`);

  const call = { description: '[Sonnet 5.5] Critique houses', subagent_type: 'visual-reviewer', model: 'sonnet', prompt: 'Critique the look of the generated houses on seed 3. [read-only: critique only]' };
  const draftsBefore = existsSync(DRAFTS) ? readdirSync(DRAFTS).length : 0;
  const file = join(dir, 'call.json');
  writeFileSync(file, JSON.stringify(call));
  const dry = await capture(['agent', '--draft', file, '--transcript', tx], repo);
  ok('the dry run refuses the brief and prints a SKELETON', dry.code === REFUSED && /SKELETON:/.test(dry.out), dry.out);
  ok('the skeleton carries the job tag and the seeds line', dry.out.includes(`dispatch-job: ${TOKENS.job.form}`) && /seeds-for-critique: name at least 12 seeds/.test(dry.out), dry.out);
  ok('the dry run saved no draft file', (existsSync(DRAFTS) ? readdirSync(DRAFTS).length : 0) === draftsBefore);

  const live = hook('dispatch-guard.mjs', { hook_event_name: 'PreToolUse', tool_name: 'Agent', session_id: 'skel-live', tool_use_id: 'toolu_skel_1', transcript_path: tx, tool_input: call }, repo, { ...env, CLAUDE_PLUGIN_ROOT: '' });
  const saved = (live.out.match(/saved as (\S+?\.json)/) || [])[1] || '';
  ok('the live refusal names a saved copy of the call and the dry run of it', live.code === REFUSED && saved && live.out.includes(`q gates agent --draft ${saved}`), live.out.slice(-600));
  ok('the saved copy holds the refused call', saved && JSON.parse(readFileSync(saved, 'utf8')).prompt === call.prompt);

  const framework = makeRepo();
  writeFileSync(join(framework, '.gitmodules'), '[submodule "rapid-game"]\n\tpath = rapid-game\n\turl = ../rapid-game\n');
  const game = { subagent_type: 'general-purpose', model: 'opus', prompt: 'Do a launch check and read the first frames. [job: fix] [model-override: fixture] [escalate: fixture]' };
  const passed = spawnSync(process.execPath, [HOOK], { cwd: framework, input: JSON.stringify({ tool_name: 'Agent', tool_input: game }), encoding: 'utf8', env: { ...process.env, CLAUDE_PLUGIN_ROOT: '' } });
  const context = (() => { try { return JSON.parse(passed.stdout).hookSpecificOutput.additionalContext; } catch { return ''; } })();
  ok('a call let through hands the model its brief warning as additionalContext', passed.status === 0 && /RG_UNATTENDED/.test(context) && /SendMessage/.test(context), `${passed.status} ${passed.stdout}`);
} finally {
  cleanup();
}
done();

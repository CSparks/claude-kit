// gate dry runs (KIT-T1733): `q gates reply --draft` and `q gates agent --draft` decide as the live hooks do on the same
// input, a block and a pass alike, and leave nothing behind: no filed ticket, no remembered block, no SESSION note, no
// registered writer. The dry run goes first each time, so a live block after it proves the run consumed no block-once.
// A directory with no project store is judged as the live hooks judge it, and the run says there is none (KIT-T1831).
// An agent brief there is judged against the project it names, and gets no PASS when it names none (KIT-T2493).
// Run: node hooks/gate-dry-run.test.mjs

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { TMP_REG, aliasDisplay, cleanup,git, hook, identify, project, reporter, tmpDir } from './test-harness.mjs';
import { FRESH_KIT } from './dispatch-guard-harness.mjs';
import { assessFields } from './lib/difficulty.mjs';
import { runGates } from '../scripts/q-gates.mjs';

const { ok, done } = reporter('gate-dry-run');
const REFUSED = 2;
const UNUSABLE = 1;
const MINUTE_MS = 60000;
const RUN = `${process.pid}-${Date.now()}`;

const bugStore = project('BUG');
const holders = process.env.CLAUDE_KIT_HOLDERS_DIR;
const turnState = tmpDir('dry-turn-state-');
const shared = { CLAUDE_KIT_REGISTRY: TMP_REG, CLAUDE_KIT_BUG_STORE: bugStore, CLAUDE_KIT_LADDER_ROOT: FRESH_KIT, CLAUDE_KIT_ALLOW_FABLE: '', CLAUDE_KIT_HOLDERS_DIR: holders, CLAUDE_KIT_TURN_STATE: turnState };
Object.assign(process.env, shared);
const liveEnv = shared;

const tickets = () => readdirSync(join(bugStore, '.ai', 'tickets')).filter((n) => n.endsWith('.md'));
const capture = async (args, cwd) => {
  let out = '';
  let err = '';
  const code = await runGates(args, { root: cwd, cwd, out: { write: (s) => { out += s; } }, err: { write: (s) => { err += s; } } });
  return { code, out, err };
};

let n = 0;
function transcript(dir, userText, startedMs) {
  const file = join(dir, `session-${RUN}-${n++}.jsonl`);
  const at = new Date(startedMs).toISOString();
  writeFileSync(file, [
    JSON.stringify({ type: 'user', timestamp: at, message: { role: 'user', content: userText } }),
    JSON.stringify({ type: 'assistant', timestamp: at, message: { role: 'assistant', model: 'claude-sonnet-5-5', content: [{ type: 'text', text: 'Working on it.' }] } }),
  ].join('\n') + '\n');
  return file;
}

function repoWithAnchor() {
  const d = identify(project('DRY'));
  writeFileSync(join(d, '.ai', 'SESSION.md'), '# Session\n');
  writeFileSync(join(d, 'a.txt'), 'one\n');
  git(['add', '-A'], d);
  git(['commit', '-qm', 'base'], d);
  return d;
}

try {
  const repo = repoWithAnchor();
  const dir = tmpDir('dry-tx-');
  const draft = (name, text) => { const f = join(dir, name); writeFileSync(f, text); return f; };
  const stop = (script, tx, reply, cwd = repo, env = liveEnv) => hook(script, { hook_event_name: 'Stop', session_id: tx.replace(/^.*[\\/]|\.jsonl$/g, ''), transcript_path: tx, last_assistant_message: reply }, cwd, env);

  const ask = 'The mesher lane is half done. Want me to wire the second lane too?';
  const txAsk = transcript(dir, 'Carry on with the mesher.', Date.now() - MINUTE_MS);
  const dryAsk = await capture(['reply', '--draft', draft('ask.txt', ask), '--transcript', txAsk], repo);
  ok('reply dry run: a prose ask is refused and names prose-ask-gate with its fix', dryAsk.code === REFUSED && dryAsk.out.includes('== prose-ask-gate ==') && dryAsk.out.includes('AskUserQuestion'));
  ok('reply dry run: nothing is filed in the kit store', tickets().length === 0);
  const liveAsk = stop('prose-ask-gate.mjs', txAsk, ask);
  ok('live prose-ask still blocks the same reply after the dry run (no block-once consumed)', liveAsk.code === REFUSED);
  ok('control: the live hook files its process-failure ticket, the dry run did not', tickets().length === 1);

  const fine = 'The mesher lane is wired; the second lane comes next in the same pass.';
  const txFine = transcript(dir, 'Carry on with the mesher.', Date.now() - MINUTE_MS);
  const dryFine = await capture(['reply', '--draft', draft('fine.txt', fine), '--transcript', txFine], repo);
  ok('reply dry run: a plain reply passes', dryFine.code === 0 && /PASS/.test(dryFine.out), dryFine.out);
  ok('live prose-ask passes the same reply', stop('prose-ask-gate.mjs', txFine, fine).code === 0);

  const txLand = transcript(dir, 'Carry on with the mesher.', Date.now() - MINUTE_MS);
  writeFileSync(join(repo, 'a.txt'), 'two\n');
  git(['commit', '-qam', 'mesher lane (DRY-T001)'], repo);
  const anchorBefore = readFileSync(join(repo, '.ai', 'SESSION.md'), 'utf8');
  const quiet = 'Done with the mesher.';
  const dryLand = await capture(['reply', '--draft', draft('land.txt', quiet), '--transcript', txLand], repo);
  ok('reply dry run: an unannounced landing is refused by land-alert', dryLand.code === REFUSED && dryLand.out.includes('== land-alert =='), dryLand.out);
  ok('reply dry run: flush passes once the landing would be noted, as live does', !dryLand.out.includes('== flush =='));
  ok('reply dry run: the SESSION anchor is untouched', readFileSync(join(repo, '.ai', 'SESSION.md'), 'utf8') === anchorBefore);
  ok('live land-alert blocks the same reply after the dry run (no alert marker written)', stop('land-alert.mjs', txLand, quiet).code === REFUSED);
  ok('live flush passes the same turn and notes the landing in the anchor', stop('flush.mjs', txLand, quiet).code === 0 && /landed [0-9a-f]{7}/.test(readFileSync(join(repo, '.ai', 'SESSION.md'), 'utf8')));

  const asked = 'Fix the kerb seam, it does not look right.';
  const txReq = transcript(dir, asked, Date.now() - MINUTE_MS);
  const busy = 'Looking into the kerb seam now.';
  const stateBefore = readdirSync(turnState).length;
  delete process.env.CLAUDE_KIT_BUG_STORE;
  const dryReq = await capture(['reply', '--draft', draft('req.txt', busy), '--transcript', txReq], repo);
  ok('reply dry run: an uncaptured request is refused by request-gate', dryReq.code === REFUSED && dryReq.out.includes('== request-gate =='));
  ok('reply dry run: no turn state was written', readdirSync(turnState).length === stateBefore);
  const liveReq = hook('request-gate.mjs', { hook_event_name: 'Stop', session_id: 'live-req', transcript_path: txReq, last_assistant_message: busy }, repo, { ...liveEnv, CLAUDE_KIT_BUG_STORE: '' });
  process.env.CLAUDE_KIT_BUG_STORE = bugStore;
  ok('live request-gate blocks the same reply after the dry run', liveReq.code === REFUSED);
  const captured = `${busy} [no-capture: fixture]`;
  const dryCaptured = await capture(['reply', '--draft', draft('req-ok.txt', captured), '--transcript', transcript(dir, asked, Date.now() - MINUTE_MS)], repo);
  ok('reply dry run: the same request with a capture receipt passes request-gate', !dryCaptured.out.includes('== request-gate =='));

  const faults = 'Two known faults are still open: the kerb seam and the bridge gap.';
  const txFault = transcript(dir, 'How are the roads?', Date.now() - MINUTE_MS);
  const dryFault = await capture(['reply', '--draft', draft('fault.txt', faults), '--transcript', txFault], repo);
  ok('reply dry run: open faults with no agent working them are refused by open-fault-dispatch', dryFault.code === REFUSED && dryFault.out.includes('== open-fault-dispatch =='));
  ok('live open-fault-dispatch blocks the same reply after the dry run', stop('open-fault-dispatch.mjs', txFault, faults).code === REFUSED);

  const mismatch = assessFields({ systems: 2, root: 'area', proof: 'numeric', ref: 'yes', coupling: 'own', context: 'm' });
  ok('assessFields derives the tier from the sum', mismatch.tag === '[difficulty: medium; systems=2 root=area proof=numeric ref=yes coupling=own context=m]' && mismatch.family === 'sonnet');
  ok('assessFields names a missing field and gives no tag', assessFields({ systems: 2, root: 'area' }).tag === '' && /proof= is missing/.test(assessFields({ systems: 2 }).problems.join(';')));

  const agentDraft = (name, call) => { const f = join(dir, name); writeFileSync(f, JSON.stringify(call)); return f; };
  const scores = 'systems=2 root=area proof=numeric ref=yes coupling=own context=m';
  const wrongTier = { description: `[${aliasDisplay('sonnet')}] Fix the gate`, subagent_type: 'implementer', model: 'sonnet', prompt: `Fix the gate. [job: fix] [difficulty: automation; ${scores}] [read-only: fixture]` };
  const txAgent = transcript(dir, 'Fix the gate.', Date.now() - MINUTE_MS);
  const dryWrong = await capture(['agent', '--draft', agentDraft('wrong.json', wrongTier), '--transcript', txAgent], repo);
  ok('agent dry run: a tier-sum mismatch is refused by dispatch-guard', dryWrong.code === REFUSED && dryWrong.out.includes('== dispatch-guard ==') && /sum to 3/.test(dryWrong.out));
  ok('agent dry run: it prints the paste-ready tag with the derived tier', dryWrong.out.includes(`[difficulty: medium; ${scores}]`) && /says automation/.test(dryWrong.out));
  const live = (call) => hook('dispatch-guard.mjs', { hook_event_name: 'PreToolUse', tool_name: 'Agent', session_id: 'live-agent', transcript_path: txAgent, tool_input: call }, repo, { ...liveEnv, CLAUDE_PLUGIN_ROOT: '' });
  ok('live dispatch-guard refuses the same call', live(wrongTier).code === REFUSED);

  const rightTier = { ...wrongTier, prompt: `Fix the gate. [job: fix] [difficulty: medium; ${scores}]` };
  const heldBefore = existsSync(holders) ? readdirSync(holders).length : 0;
  const dryRight = await capture(['agent', '--draft', agentDraft('right.json', rightTier), '--transcript', txAgent], repo);
  const liveRight = live(rightTier);
  ok('agent dry run and live guard agree on a well-formed writer call', (dryRight.code === 0) === (liveRight.code === 0), `${dryRight.out}\n---\n${liveRight.out}`);
  ok('agent dry run: a passing writer call passes', dryRight.code === 0, dryRight.out);
  const stopWarning = /WARN[^\n]*no stop condition/;
  const tuning = (name, extra) => capture(['agent', '--draft', agentDraft(name, { ...rightTier, prompt: `${rightTier.prompt} Tune the weights.${extra}` }), '--transcript', txAgent], repo);
  const unbounded = await tuning('unbounded.json', '');
  const bounded = await tuning('bounded.json', ' Stop after 20 minutes.');
  ok('KIT-T2170 agent dry run: a tuning brief with no stop condition passes with a WARN line', unbounded.code === 0 && stopWarning.test(unbounded.out), unbounded.out);
  ok('KIT-T2170 agent dry run: a tuning brief that names a stop draws no warning', !stopWarning.test(bounded.out), bounded.out);
  mkdirSync(holders, { recursive: true });
  ok('agent dry run registered no writer; the live pass did', heldBefore === 0 && readdirSync(holders).length > 0);
  ok('the gate texts name both dry runs', (await capture(['reply'], repo)).out.includes('q gates reply --draft') && (await capture(['agent'], repo)).out.includes('q gates agent --draft'));

  const thirdParty = tmpDir('dry-bare-');
  execFileSync('git', ['init', '-q'], { cwd: thirdParty });
  const noGit = tmpDir('dry-nogit-');
  const catchAll = project('UNB');
  process.env.CLAUDE_KIT_UNBOUNDED_AI = join(catchAll, '.ai');
  const passed = (r) => r.code === 0 && /no project store/.test(r.out) && /PASS/.test(r.out) && !/REFUSED/.test(r.out);

  for (const [where, cwd] of [['a third-party git root', thirdParty], ['a directory with no git root', noGit]]) {
    const reply = await capture(['reply', '--draft', draft('bare-fine.txt', fine), '--transcript', txFine], cwd);
    ok(`reply dry run: ${where} with no store passes a plain reply and says there is no store`, passed(reply), reply.out + reply.err);
    const agent = await capture(['agent', '--draft', agentDraft('bare.json', rightTier), '--transcript', txAgent], cwd);
    ok(`KIT-T2493 agent dry run: ${where} with no store gives no PASS and says nothing judged it`, agent.code === UNUSABLE && /no project store/.test(agent.out) && /NOT JUDGED/.test(agent.out) && !/PASS/.test(agent.out), agent.out + agent.err);
    for (const [form, named] of [['a file path', `Fix ${join(repo, 'a.txt')}.`], ['a tree tag', `[tree: ${repo}]`]]) {
      const found = await capture(['agent', '--draft', agentDraft('named.json', { ...rightTier, prompt: `${rightTier.prompt} ${named}` }), '--transcript', txAgent], cwd);
      ok(`KIT-T2493 agent dry run: ${where} judges the project the brief names by ${form}`, found.out.includes('judged as a call made in') && !/NOT JUDGED/.test(found.out), found.out + found.err);
    }
  }

  const filedBefore = tickets().length;
  const txBare = transcript(dir, 'Carry on with the mesher.', Date.now() - MINUTE_MS);
  const bareAsk = await capture(['reply', '--draft', draft('bare-ask.txt', ask), '--transcript', txBare], thirdParty);
  ok('reply dry run: with no project store a check the live hook runs there still refuses', bareAsk.code === REFUSED && bareAsk.out.includes('== prose-ask-gate ==') && /no project store/.test(bareAsk.out), bareAsk.out);
  ok('reply dry run: with no project store nothing is filed', tickets().length === filedBefore);
  const liveBare = stop('prose-ask-gate.mjs', txBare, ask, thirdParty, { ...liveEnv, CLAUDE_KIT_UNBOUNDED_AI: join(catchAll, '.ai') });
  ok('live prose-ask blocks the same reply in the same directory after the dry run', liveBare.code === REFUSED, liveBare.out);

  const gone = join(noGit, 'no-such-folder');
  const goneDrafts = [['reply', draft('gone.txt', fine)], ['agent', agentDraft('gone.json', rightTier)], ['question', draft('gone-question.json', '[]')]];
  for (const [name, file] of goneDrafts) {
    const missing = await capture([name, '--draft', file], gone);
    ok(`${name} dry run: a directory that does not exist is unusable input, never a pass`, missing.code === UNUSABLE && /not a directory/.test(missing.err) && !/PASS/.test(missing.out), missing.out + missing.err);
  }
} finally {
  cleanup();
}
done();

// reply-shape-notice (KIT-T1944): every prompt of the main thread carries the closing-reply shape before the reply is
// written, with the project's own line ceiling; where the closing-reply gate would not judge, nothing is said.
// Run: node hooks/reply-shape-notice.test.mjs

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { cleanup, hook, project, reporter, tmpDir } from './test-harness.mjs';
import { isRider, ridersFor } from './legacy/lib/riders.mjs';
import { CLOSING_DEFAULTS } from './lib/stop-rules-config.mjs';
import { proseAsks } from './lib/prose-ask.mjs';
import { closingProblems } from './lib/closing-reply.mjs';

const { ok, done } = reporter('reply-shape-notice');
const SCRIPT = 'reply-shape-notice.mjs';
const OWN_CEILING = CLOSING_DEFAULTS.lines + 4;

const prompt = (repo, text, extra = {}) => hook(SCRIPT, { hook_event_name: 'UserPromptSubmit', session_id: 'S1', prompt: text, ...extra }, repo);
const context = (r) => { try { return JSON.parse(r.out.trim()).hookSpecificOutput.additionalContext; } catch { return ''; } };
const configure = (repo, yaml) => writeFileSync(join(repo, '.ai', 'config.yml'), yaml);

try {
  ok('the line rides the prompt carrier every open session already runs', isRider(SCRIPT) && ridersFor('UserPromptSubmit', 'capture-prompt.mjs').some((r) => r.script === SCRIPT));
  const repo = project('shape');
  const line = context(prompt(repo, 'why is the road flat?'));
  ok('a prompt carries the shape: first line answers, no headings, commit lists elsewhere', /first line answers/.test(line) && /no headings/.test(line) && /commit lists/.test(line), line);
  ok(`and the length as a soft ceiling of ${CLOSING_DEFAULTS.lines} lines`, line.includes(`about ${CLOSING_DEFAULTS.lines} lines`) && /longer (?:only )?when/.test(line), line);
  ok('it is one line', line.length > 0 && !line.includes('\n'), line);
  ok('it names the dry run of every Stop check before the reply goes out', /q gates reply --draft/.test(line) && /name who acts/i.test(line), line);
  const [told, reported] = /not "([^"]+)" but "([^"]+)"/.exec(line)?.slice(1) || [];
  ok('it shows the "tell me" sentence about a session that the gate blocks, and its accepted form (KIT-T2250)', /tell me/.test(told || '') && proseAsks(told).length > 0 && !!reported && proseAsks(reported).length === 0, line);
  // The shape a gate refuses and the form it passes are both shown before the reply is written (KIT-T2237).
  const [refused, accepted] = [/never "([^"]+)"/.exec(line)?.[1], /write "([^"]+)"/.exec(line)?.[1]];
  ok('it names an assumption that invites correction, with the refused example the gate blocks', /assum/i.test(line) && /correct/i.test(line) && !!refused && proseAsks(refused).length > 0, line);
  ok('and the accepted form, which the gate passes', !!accepted && proseAsks(accepted).length === 0, accepted);
  const label = /a bold label on its own line, "([^"]+)", is one/.exec(line)?.[1];
  ok('it names a bold section label as a heading, with an example the reply gate refuses (KIT-T2242)', !!label && closingProblems(`Done.\n${label}\nText.`, '').length > 0, line);
  const [opener, plain] = /one that opens a list, "([^"]+)" over its bullets: open the list with a plain sentence, "([^"]+)"/.exec(line)?.slice(1) || [];
  const listed = (first) => closingProblems(`Done.\n\n${first}\n- the hall\n- the pits`, '');
  ok('it names a bold label that opens a list, refused by the reply gate, and the plain sentence that passes (KIT-T2439)', !!opener && listed(opener).length > 0 && !!plain && listed(plain).length === 0, line);
  ok('the next prompt of the session carries it again',context(prompt(repo, 'and now?')) === line);
  ok('a task notification carries it too, whatever words it holds: the reply after it is judged the same', context(prompt(repo, '<task-notification>report on the run in detail</task-notification>')) === line);
  ok('a reply he asked to expand is exempt', context(prompt(repo, 'walk me through it')) === '');
  ok('a slash command turn is exempt', context(prompt(repo, '/standup')) === '');
  ok('a subagent prompt is never told', context(prompt(repo, 'fix it', { agent_id: 'a1' })) === '');
  configure(repo, `closing_reply_max_lines: ${OWN_CEILING}\n`);
  ok('the ceiling is the project\'s own', context(prompt(repo, 'carry on')).includes(`about ${OWN_CEILING} lines`));
  writeFileSync(join(repo, '.claude-kit-ignore.yaml'), 'closing-reply:\n  - "."\n');
  ok('a project that excluded the gate is told nothing', context(prompt(repo, 'carry on')) === '');
  ok('a folder without a store is told nothing', context(prompt(tmpDir('shape-bare-'), 'carry on')) === '');
} finally {
  cleanup();
}
done();

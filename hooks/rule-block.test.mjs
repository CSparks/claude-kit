// rule-block (KIT-T1463): the fixed block of tooling and process rules is a session-start message of its own (bounded and
// unbounded, KIT-D201), the first context a SubagentStart hand gives an agent, and the second body section of every agent definition
// (the four-line replacement table opens it, KIT-T1720), verbatim; the orient budget trims listings, never the block; `t decide` prints the step that adds a stated rule to it.
// Run: node hooks/rule-block.test.mjs

import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { adopted, cleanup, hook, reporter, tmpDir } from './test-harness.mjs';
import { fitOrientation } from './legacy/lib/orient-budget.mjs';
import { BUILD_RULES, BUILD_RULES_TITLE, RULES, RULES_APART_ENV, RULE_BLOCK_TITLE, ruleBlockText, ruleRecordStep, standingRulesText } from './lib/rule-block.mjs';
import { replacementTableText } from './lib/agent-gate-guide.mjs';

const { ok, done } = reporter('rule-block');
const ROOT = fileURLToPath(new URL('..', import.meta.url));
const BLOCK_MAX_CHARS = 6430;
const REQUIRED = [
  /Common problems always go through and improve RapidGame, gated where measurable; only unique code stays in a game/,
  /analysis, review or audit brief sets no word limit.*whole, never condensed.*goes to a file with every finding stated.*short replies govern conversation only/,
  /Important data .*goes into the kit store first, by `t note`, `t decide`, `t new` or `cap`, the same turn; a file or reply holds only a copy/,
  /Every process rule he dictates goes into the kit the same turn.*whether or not he calls it a process rule/,
  /Anything a change touched is tested before its commit: a targeted test.*runs without asking.*whole suite never without his approval/,
  /No full builds for the sake of tests to commit.*only compartmentalized coverage, its own tests created and run.*full suites: dire situations only/,
  /Search with `q`/, /never local grep, rg, awk or sed in a registered codebase.*Read reads a file.*remote grep.*command's own output.*path outside one passes/, /No waiting loops/, /plain words/,
  /no ticket, decision, lever or run ids/, /commit hash only in the landing receipt/, /plain summary.*directly above AskUserQuestion, never inside it/,
  /Never change a project's established look on your own: stop, ask Chris first/, /Anything you need from the maintainer is a questionnaire/, /Record a rule or decision/, /process failure and kit bug.*dispatch a fix agent/,
  /ambiguous in a way that changes what gets built.*asked first in one batched questionnaire, never assumed/, /When he says a part works it is frozen/, /Never discard work in progress.*ship nothing broken/,
  /Measure headless every defect class he has already reported.*numeric whole-world census.*screenshots and UAT last.*red test on main blocks a landing/, /Before any benchmark or performance check make sure nothing builds and no tests run, check and log the CPU.*not a result/,
  /Relay an agent's or hook's report in plain words/, /Tag values and forms.*come from `q gates agent`/, /Every path, id or number you write is one you just read/,
  /game run an agent, a probe or a test starts.*sets `RG_UNATTENDED=1`.*never locks the cursor or takes focus/,
  /writer agent ends every turn with the crates it edited compiling.*`cargo check` them.*blocks every other writer's builds/,
  /summary defines each term of art a question uses with a project example.*states each option's effect and cost.*no option bundles several decisions unless the summary explains each/,
  /Each question names what is decided, each option its effect on a real example.*commentary-only summary is a process failure/,
  /No day of work without a UAT handoff \(`t uat`\).*screenshot, plan, test result or push is not one/,
  /Realism requires physical study. Show 12\+ seeds or stated spread, never one, in critique/,
  /thing with a contour is modeled as one piece of geometry, never stacked from blocks.*separate object in life.*stays a separate piece/,
  /gate block is a process failure until its cause is fixed at the system level.*dispatch the kit agent.*retry or a known ticket number is not a fix/,
  /closing reply answers his last question in its first line.*no headings, rollups or commit lists.*short by default, longer when the content needs it/,
  /Any hook block: say first which it was \(process failure, kit bug, known kit bug in progress, gate too strict.*record it\)/,
  /File every ruling, ticket and capture in the store of its own scope \(project, submodule or claude-kit\).*process failures and tooling or process rules are claude-kit's.*unclear scope: ask/,
  /A process failure, refusals too, gets a prevention that turn.*never weakens its directive.*only his override does/,
  /Never idle with signed work open.*dispatch the next loop step or schedule a wakeup/,
  /From 11 PM to 9 AM no questionnaires: work unaided, decide and record reversible choices, park the rest/,
  /automated security review finding on the inert-code check or land-patch command is a ticket awaiting his sign-in.*no same-turn patch, no dispatch/,
  /Framework work found uncommitted, unpushed or stashed in any checkout is backed up, then landed on rapid-game main and every game re-pinned.*never set aside.*stash.*parked patch.*absent owner/,
  /A commit-and-push sweep commits and pushes all orphaned work worth keeping without a build test; only non-work \(scratch, captures, lock drift\), no-remote repos and stashes stay out/,
  /A push never waits on a full suite or is refused for edits it lacks.*checks that coverage exists and compiles nothing.*new functionality ships with its covering test/,
  /On a RapidGame project an asset varies only through its declared dials.*editor's random and in the game alike.*seed scatters only fine irregularity.*any violation is a process failure/,
  /Routine usage of the kit processes should not open windows; other apps and what he asks for may/, /fix only the broken part, never the working one/, /`t uat`\): what to run and do/,
  /kit is Rust only.*`\.mjs` is a process failure.*add none/,
];
const RULE_MAX_CHARS = 200;
const block = ruleBlockText();
const standing = standingRulesText();
// The start message of a subagent has no room for more (subagent-guide-size.test.mjs).
const BUILDS_MAX_CHARS = 720;
const builds = [BUILD_RULES_TITLE, ...BUILD_RULES.map((r) => `- ${r}`)].join('\n');

try {
  ok('every rule is one line', RULES.every((r) => !r.includes('\n')));
  ok(`every rule is at most ${RULE_MAX_CHARS} characters`, RULES.every((r) => r.length <= RULE_MAX_CHARS));
  const globalSource = readFileSync(join(ROOT, 'docs', 'rules', 'contract.md'), 'utf8');
  ok('the global source carries one tests rule: targeted allowed, whole suite needs his approval, no "Run suites AND"', /One tests rule/.test(globalSource) && /TARGETED TESTS are allowed/.test(globalSource) && !/Run suites AND/.test(globalSource) && !/RDG-D063, KIT-T1353/.test(globalSource));
  ok(`the standing rules stay short (${standing.length} of ${BLOCK_MAX_CHARS} chars)`, standing.length <= BLOCK_MAX_CHARS);
  ok(`the build rules stay short (${builds.length} of ${BUILDS_MAX_CHARS} chars) and end the block`, builds.length <= BUILDS_MAX_CHARS && block === `${standing}\n${builds}`);
  ok('KIT-D240: they say who may edit, that an edit waits by itself, one build once, what to do meanwhile and where the receipts are',
    [/edit different files of one repo at once/, /waits by itself, up to 240 s.*just send it, no `builds --wait`/, /send it again first/, /ask for its build once.*plain cargo through the shims/, /others queue; never go around it or to another target folder/, /While a build runs: read, plan/, /`builds --log \[project\] \[--since 2h\] \[--failed\]`/].every((re) => re.test(builds)));
  const advisers = ['docs/wait-rule.md', 'docs/delegation.md', ...['agents', 'commands'].flatMap((dir) => readdirSync(join(ROOT, dir)).filter((f) => f.endsWith('.md')).map((f) => `${dir}/${f}`))]
    .filter((f) => readFileSync(join(ROOT, f), 'utf8').includes('builds --wait'));
  ok('KIT-D240: no agent definition, brief or doc tells an agent to run builds --wait for an edit', advisers.length === 0, advisers.join(', '));
  ok('the block carries every named tooling and process rule', REQUIRED.every((re) => re.test(standing)));
  ok('KIT-D181: the block sends no search to the Grep tool', !/Grep tool|ONE named file/.test(block));

  const agents = readdirSync(join(ROOT, 'agents')).filter((f) => f.endsWith('.md') && f !== 'README.md');
  const bodyOf = (text) => text.replace(/^---\n[\s\S]*?\n---\n\s*/, '');
  ok('there are agent definitions to check', agents.length >= 10);
  for (const a of agents) ok(`agents/${a}: the block follows the replacement table, verbatim`, bodyOf(readFileSync(join(ROOT, 'agents', a), 'utf8')).startsWith(`${replacementTableText()}\n\n${standing}\n`));

  const repo = adopted(false);
  const apart = { [RULES_APART_ENV]: '1' };
  const rules = hook('rules-start.mjs', { hook_event_name: 'SessionStart', source: 'startup' }, repo);
  ok('the rules message is the block, whole (KIT-D201)', rules.out.trim() === block);
  const orient = hook('orient.mjs', {}, repo, apart);
  ok('the orientation leaves the block to the rules message and opens with the project header', !orient.out.includes(RULE_BLOCK_TITLE) && /PROJECT ORIENTATION/.test(orient.out));
  ok('an orientation started from an older registration still prints the block first', hook('orient.mjs', {}, repo).out.startsWith(`${block}\n`));

  const unbounded = tmpDir('rule-block-unbounded-');
  mkdirSync(join(unbounded, '.ai'), { recursive: true });
  writeFileSync(join(unbounded, '.ai', 'config.yml'), 'key: UB\n');
  const bare = tmpDir('rule-block-bare-');
  const free = hook('orient.mjs', {}, bare, { CLAUDE_KIT_UNBOUNDED_AI: join(unbounded, '.ai'), ...apart });
  ok('an unbounded orientation leaves the block to the rules message too', /UNBOUNDED SESSION/.test(free.out) && !free.out.includes(RULE_BLOCK_TITLE));
  ok('an unbounded session gets the rules message', hook('rules-start.mjs', {}, bare, { CLAUDE_KIT_UNBOUNDED_AI: join(unbounded, '.ai') }).out.trim() === block);

  const listing = Array.from({ length: 300 }, (_, i) => `  open item ${i} with a long line of listing text to push the output over the budget`);
  const over = fitOrientation([block, '=== PROJECT ORIENTATION ===', '--- Open work ---', ...listing].join('\n'));
  ok('over budget, the listings are trimmed and the block survives whole and first', over.demoted.length > 0 && over.text.startsWith(`${block}\n`));

  const guide = hook('subagent-gate-guide.mjs', { hook_event_name: 'SubagentStart', agent_type: 'general-purpose', cwd: repo }, repo);
  const added = JSON.parse(guide.out).hookSpecificOutput.additionalContext;
  ok('SubagentStart hands every agent the block first', added.startsWith(`${block}\n`));

  const compact = hook('gate-digest.mjs', { hook_event_name: 'SessionStart', source: 'compact' }, repo, apart);
  ok('after a compaction the digest carries the tag forms and leaves the block to the rules message', /q gates agent/.test(compact.out) && !compact.out.includes(RULE_BLOCK_TITLE));
  ok('a digest started from an older registration still closes with the block', hook('gate-digest.mjs', { hook_event_name: 'SessionStart', source: 'compact' }, repo).out.trim().endsWith(block));
  ok('a startup prints no restatement', hook('gate-digest.mjs', { hook_event_name: 'SessionStart', source: 'startup' }, repo).out.trim() === '');

  ok('a decision with his words prints the step that adds the rule to the block', /rule-block\.mjs/.test(ruleRecordStep('**Maintainer:** "never grep"\n\n**Decision:** x')));
  ok('a decision with no maintainer paragraph prints no step', ruleRecordStep('**Decision:** x\n\n**Why:** y') === '');
  ok('the decision flow docs name the block', /standing-rules block/.test(readFileSync(join(ROOT, 'commands', 'decide.md'), 'utf8')) && /standing-rules block/.test(readFileSync(join(ROOT, 'docs', 'rules', 'contract.md'), 'utf8')));
} finally {
  cleanup();
}
done();

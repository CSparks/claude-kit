// rules-start (KIT-D201, KIT-T2016): every session start (startup, resume, clear, compact) prints the standing-rules block
// whole, exactly once, in a message of its own; the orientation and the compaction digest leave it out when the registration
// passes --rules-apart, and keep it when an older registration does not, so no session is ever left without the rules.
// Run: node hooks/rules-start.test.mjs

import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { ENV, HOOKS, adopted, cleanup, reporter, tmpDir } from './test-harness.mjs';
import { ORIENT_BUDGET_BYTES } from './lib/orient-budget.mjs';
import { RULE_BLOCK_TITLE, ruleBlockText } from './lib/rule-block.mjs';

const { ok, done } = reporter('rules-start');
const SOURCES = ['startup', 'resume', 'clear', 'compact'];
const SCRIPT_AND_ARGS = /compat-run\.mjs"?\s+([a-z0-9-]+\.mjs)((?:\s+--[a-z-]+)*)/;
const block = ruleBlockText();
const bytes = (s) => Buffer.byteLength(s, 'utf8');
const copies = (text) => text.split(RULE_BLOCK_TITLE).length - 1;

// Each SessionStart command the registration runs for `source`: [script, ...flags].
const registered = (source) => JSON.parse(readFileSync(join(HOOKS, 'hooks.json'), 'utf8')).hooks.SessionStart
  .filter((group) => !group.matcher || new RegExp(`^(?:${group.matcher})$`).test(source))
  .flatMap((group) => group.hooks.map((h) => SCRIPT_AND_ARGS.exec(h.command)))
  .filter(Boolean)
  .map((m) => [m[1], ...m[2].trim().split(/\s+/).filter(Boolean)]);

const launch = (args, source, cwd, env = {}) => {
  const r = spawnSync(process.execPath, [join(HOOKS, 'compat-run.mjs'), ...args], {
    cwd, encoding: 'utf8', env: { ...ENV, CLAUDE_KIT_LIVE: '1', ...env },
    input: JSON.stringify({ hook_event_name: 'SessionStart', source, cwd, session_id: 'sess-rules' }),
  });
  return r.stdout || '';
};

const printsRules = (script) => readFileSync(join(HOOKS, script), 'utf8').includes('rule-block');

try {
  ok(`the block fits one message (${bytes(block)} of ${ORIENT_BUDGET_BYTES} bytes)`, bytes(block) <= ORIENT_BUDGET_BYTES);

  const repo = adopted(false);
  for (const source of SOURCES) {
    const commands = registered(source);
    const rulesRuns = commands.filter(([script]) => script === 'rules-start.mjs');
    const others = commands.filter(([script]) => script !== 'rules-start.mjs' && printsRules(script));
    ok(`${source}: the registration runs the rules message once`, rulesRuns.length === 1);
    ok(`${source}: every other start hook that can print the block is told --rules-apart`, others.length > 0 && others.every((args) => args.includes('--rules-apart')));
    const outputs = commands.filter(([script]) => script === 'rules-start.mjs' || printsRules(script)).map((args) => launch(args, source, repo));
    ok(`${source}: exactly one whole copy of the block across the start messages`, outputs.reduce((n, o) => n + copies(o), 0) === 1 && outputs.some((o) => o.trim() === block));
  }

  const old = launch(['orient.mjs'], 'resume', repo);
  ok('an older registration (no --rules-apart) still gets the block whole from the orientation', old.includes(`${block}\n`));
  ok('an older registration still gets the block after a compaction from the digest', launch(['gate-digest.mjs'], 'compact', repo).trim().endsWith(block));

  // KIT-T2166: a non-plugin install wires the start hooks as the plugin registration does.
  const startFlags = (file, pattern) => new Map(JSON.parse(readFileSync(join(HOOKS, '..', file), 'utf8')).hooks.SessionStart
    .filter((group) => !group.matcher)
    .flatMap((group) => group.hooks.map((h) => pattern.exec(h.command)))
    .filter(Boolean)
    .map((m) => [m[1], m[2].trim()]));
  const plugin = startFlags('hooks/hooks.json', SCRIPT_AND_ARGS);
  const recommended = startFlags('user-config/settings.recommended.json', /\/hooks\/([a-z0-9-]+\.mjs)"?((?:\s+--[a-z-]+)*)/);
  const differing = [...recommended].filter(([script, flags]) => plugin.get(script) !== flags).map(([script]) => script);
  ok(`the recommended settings pass each start hook the plugin's flags${differing.length ? ` (differing: ${differing.join(', ')})` : ''}`, differing.length === 0);
  ok('the recommended settings wire the orientation and the rules message it leaves the block to', recommended.get('orient.mjs') === '--rules-apart' && recommended.has('rules-start.mjs'));

  const unbounded = tmpDir('rules-start-unbounded-');
  mkdirSync(join(unbounded, '.ai'), { recursive: true });
  writeFileSync(join(unbounded, '.ai', 'config.yml'), 'key: UB\n');
  const bare = tmpDir('rules-start-bare-');
  const env = { CLAUDE_KIT_UNBOUNDED_AI: join(unbounded, '.ai') };
  ok('an unbounded session gets the rules message', launch(['rules-start.mjs'], 'startup', bare, env).trim() === block);
  const freeOrient = launch(['orient.mjs', '--rules-apart'], 'startup', bare, env);
  ok('an unbounded orientation leaves the block to the rules message', /UNBOUNDED SESSION/.test(freeOrient) && copies(freeOrient) === 0);

  const broken = tmpDir('rules-start-broken-');
  copyFileSync(join(HOOKS, 'rules-start.mjs'), join(broken, 'rules-start.mjs'));
  const failed = spawnSync(process.execPath, [join(broken, 'rules-start.mjs')], { encoding: 'utf8', input: '{}' });
  ok('a block that cannot be loaded is said, never silent', failed.status === 0 && /STANDING RULES NOT PRINTED/.test(failed.stdout));
} finally {
  cleanup();
}
done();

// shell-checks-harness — runs the shell checks of one call both ways, each check as a process of its own and all of them through the
// shared process, and says where the two differ (KIT-T2257). Used by shell-checks-parity.test.mjs and its -refused twin.
//
//   compareCalls(calls, ok)           runs every call both ways, each way in its own copy of one repo, and reports through `ok`
//     calls: { name: { command, tool?, background?, agent?, refusedBy? } }; a call no check refuses also runs its two after-events
//   sideOf(name, { repo })            -> { env, repo, dir }: one way's private state, store, registry and home
//   runApart(payload, side)           -> Promise<[{ script, status, stdout, stderr }]>, each check its own process
//   runTogether(payload, side)        -> the same rows through the shared process
//   differences(a, b, sides)          -> [text], one line per check whose status or texts differ once paths, times and pids are blanked
//   stateDifferences(sides)           -> [text], one line per state file only one way left, or left with other content

import { spawn } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { hookLimitMs } from './lib/hook-limits.mjs';
import { runInLanes } from './lib/shared-run/lanes.mjs';
import { SHELL_GROUP, checksFor } from './lib/shared-run/shell-checks-list.mjs';
import { ENV, HOOKS, git, project, tmpDir } from './test-harness.mjs';

const SHOWN = 300;
const LAUNCH_MARGIN_MS = 140000;

export function sideOf(name, { repo, env = {} }) {
  const dir = tmpDir(`kit-parity-${name}-`);
  const registry = join(dir, 'registry.json');
  writeFileSync(registry, '{}\n');
  for (const sub of ['state', 'holders', 'home', 'reap']) mkdirSync(join(dir, sub));
  const store = project('required');
  return {
    repo,
    dir,
    store,
    env: {
      ...ENV,
      CLAUDE_KIT_TURN_STATE: join(dir, 'state'),
      CLAUDE_KIT_HOLDERS_DIR: join(dir, 'holders'),
      CLAUDE_KIT_REAP_STAMP_DIR: join(dir, 'reap'),
      CLAUDE_KIT_SEARCH_LOG_DIR: join(dir, 'search-log'),
      CLAUDE_KIT_CACHE_DIR: join(dir, 'cache'),
      CLAUDE_KIT_DB: join(dir, 'kit.sqlite'),
      CLAUDE_KIT_BUG_STORE: store,
      CLAUDE_KIT_REGISTRY: registry,
      CLAUDE_HOME: join(dir, 'home'),
      CLAUDE_KIT_WRITE_SETTLE_MS: '100',
      ...env,
    },
  };
}

const payloadFor = (payload, side) => ({ ...payload, cwd: side.repo });

function alone(script, input, side) {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [join(HOOKS, script)], { cwd: side.repo, env: side.env, windowsHide: true });
    const row = { script, stdout: '', stderr: '' };
    child.stdout.on('data', (c) => { row.stdout += c; });
    child.stderr.on('data', (c) => { row.stderr += c; });
    child.on('close', (status) => resolve({ ...row, status }));
    child.stdin.end(input);
  });
}

// The checks after a call read files other checks of that call write (commit-stamp's ticket line, shell-writes' ledger), so started at
// once their records depend on which is faster: they run one by one here.
export async function runApart(payload, side) {
  const input = JSON.stringify(payloadFor(payload, side));
  const scripts = checksFor(payload.hook_event_name, payload.tool_name);
  if (payload.hook_event_name === 'PreToolUse') return Promise.all(scripts.map((script) => alone(script, input, side)));
  const rows = [];
  for (const script of scripts) rows.push(await alone(script, input, side));
  return rows;
}

export async function runTogether(payload, side) {
  const scripts = checksFor(payload.hook_event_name, payload.tool_name);
  const saved = { env: process.env, cwd: process.cwd() };
  process.env = { ...side.env };
  process.chdir(side.repo);
  try {
    const results = await runInLanes(
      scripts.map((script) => ({ file: join(HOOKS, script), limitMs: hookLimitMs(script, side.env) })),
      { input: JSON.stringify(payloadFor(payload, side)), laneFile: join(HOOKS, SHELL_GROUP), endBy: Date.now() + LAUNCH_MARGIN_MS },
    );
    return scripts.map((script, i) => ({ script, ...results[i] }));
  } finally {
    process.env = saved.env;
    process.chdir(saved.cwd);
  }
}

const spellings = (given) => [given, realpathSync.native(given)].flatMap((path) => [path, path.replace(/\\/g, '/'), path.replace(/\\/g, '\\\\'), path.replace(/[:\\/ ]/g, '-')]);

function blanked(text, side) {
  let out = String(text || '');
  for (const [path, name] of [[side.repo, 'REPO'], [side.store, 'STORE'], [side.dir, 'SIDE']]) {
    for (const spelling of spellings(path)) out = out.split(spelling).join(name).split(spelling.toLowerCase()).join(name);
  }
  return out
    .replace(/\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}(?::\d{2}(?:\.\d+)?Z?)?/g, 'TIME')
    .replace(/\b\d{13}(?:\.\d+)?\b/g, 'MS')
    .replace(/(shell|prehash|call|p)([\w-]*):\d+/g, '$1$2:PID')
    .replace(/CLAUDE_KIT_CLAIMS_STAMP='?[\w.-]+/g, 'STAMP')
    .replace(/\b[0-9a-f]{32,}\b/g, 'NONCE');
}

export function differences(a, b, [sideA, sideB]) {
  return a.flatMap((row, i) => {
    const other = b[i];
    const fields = ['stdout', 'stderr'].filter((f) => blanked(row[f], sideA) !== blanked(other[f], sideB));
    if (row.status === other.status && !fields.length) return [];
    return [`${row.script}: status ${row.status} / ${other.status} ${fields.map((f) => `${f} ${JSON.stringify(blanked(row[f], sideA).slice(0, SHOWN))} / ${JSON.stringify(blanked(other[f], sideB).slice(0, SHOWN))}`).join(' ')}`];
  });
}

function filesUnder(dir, at = dir) {
  if (!existsSync(at)) return [];
  return readdirSync(at, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? filesUnder(dir, join(at, entry.name)) : [relative(dir, join(at, entry.name))]));
}

const SUBAGENT = { agent_id: 'agentparity', agent_type: 'implementer' };

function seedRepo() {
  const dir = project('required');
  mkdirSync(join(dir, 'src'));
  writeFileSync(join(dir, 'src', 'a.ts'), 'export const a = 1;\n');
  writeFileSync(join(dir, '.ai', 'tickets', 'KIT-T001-x.md'), '---\nid: KIT-T001\ntitle: x\nstatus: doing\n---\n\n## Notes\n\n## History\n');
  git(['add', '-A'], dir);
  git(['commit', '-q', '-m', 'seed (implements KIT-T001)'], dir);
  writeFileSync(join(dir, 'src', 'a.ts'), 'export const a = 2;\n');
  writeFileSync(join(dir, 'src', 'b.ts'), 'export const b = 2;\n');
  git(['add', 'src/b.ts'], dir);
  return dir;
}

export async function compareCalls(calls, ok) {
  const seed = seedRepo();
  // Names of one length, so a state file that records another file's size records the same one.
  const sides = ['apart', 'joint'].map((name) => {
    const repo = join(tmpDir(`kit-parity-repo-${name}-`), 'proj');
    cpSync(seed, repo, { recursive: true });
    return sideOf(name, { repo });
  });
  const compare = async (label, payload, refusedBy) => {
    const [apart, together] = await Promise.all([runApart(payload, sides[0]), runTogether(payload, sides[1])]);
    const found = differences(apart, together, sides);
    ok(`${label}: every check answers the same${found.length ? `\n${found.join('\n')}` : ''}`, !found.length);
    if (refusedBy) ok(`${label}: ${refusedBy} refuses it both ways`, [apart, together].every((rows) => rows.find((r) => r.script === refusedBy)?.status === 2));
  };

  let call = 0;
  for (const [name, { command, tool = 'Bash', background, agent, refusedBy }] of Object.entries(calls)) {
    call += 1;
    const payload = {
      session_id: 'parity', tool_use_id: `call-${call}`, tool_name: tool, transcript_path: '', ...(agent ? SUBAGENT : {}),
      tool_input: { command, description: 'a call', ...(background ? { run_in_background: true } : {}) },
    };
    await compare(`before ${name}`, { ...payload, hook_event_name: 'PreToolUse' }, refusedBy);
    if (refusedBy) continue;
    for (const { repo } of sides) writeFileSync(join(repo, `made-${call}.ts`), 'export const made = 1;\n');
    await compare(`after ${name}`, { ...payload, hook_event_name: 'PostToolUse', tool_response: { stdout: 'done', stderr: '' } });
    await compare(`after ${name} failed`, { ...payload, hook_event_name: 'PostToolUseFailure', error: 'exit 1' });
  }
  const left = stateDifferences(sides);
  ok(`the state files of both ways are the same${left.length ? `\n${left.join('\n')}` : ''}`, !left.length);
}

const STATE_FOLDERS = ['state', 'holders', 'reap', 'search-log', 'home'];

export function stateDifferences(sides) {
  const [a, b] = sides.map((side) => new Map(STATE_FOLDERS.flatMap((folder) => filesUnder(join(side.dir, folder)).map((file) => [
    blanked(`${folder}/${file}`, side), blanked(readFileSync(join(side.dir, folder, file), 'utf8'), side),
  ]))));
  return [...new Set([...a.keys(), ...b.keys()])].flatMap((file) => (a.get(file) === b.get(file) ? [] : [`${file}: ${JSON.stringify(a.get(file)?.slice(0, SHOWN))} / ${JSON.stringify(b.get(file)?.slice(0, SHOWN))}`]));
}

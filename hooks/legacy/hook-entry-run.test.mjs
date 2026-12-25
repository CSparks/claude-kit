// hook-entry-run (KIT-T1357): a subagent's command that runs a kit hook entry point is refused, so a made-up payload piped
// into agent-roster.mjs cannot release another agent's claims; tests, git and read commands that name the path pass.
// Run: node hooks/hook-entry-run.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { hookEntryNames, runsHookEntry } from './lib/hook-entries.mjs';

const repo = mkdtempSync(join(tmpdir(), 'her-'));
execFileSync('git', ['init', '-q'], { cwd: repo });
mkdirSync(join(repo, '.ai'));
const GATE = fileURLToPath(new URL('./claims-release-gate.mjs', import.meta.url));
const gate = (command, { agent = 'subAgent1', tool = 'Bash' } = {}) => spawnSync(process.execPath, [GATE], {
  cwd: repo, encoding: 'utf8', env: process.env,
  input: JSON.stringify({ session_id: 'S1', ...(agent ? { agent_id: agent } : {}), tool_name: tool, tool_input: { command } }),
});

let fails = 0;
const check = (name, cond, detail = '') => { console.log(`  ${cond ? 'ok  ' : 'FAIL'}  ${name}${cond ? '' : `  ${detail}`}`); if (!cond) fails++; };

const names = hookEntryNames();
check('the entry names come from hooks.json, launchers included', ['agent-roster.mjs', 'flush.mjs', 'dispatch-guard.mjs', 'compat-run.mjs', 'compat-core.mjs', 'shell-checks.mjs', 'commit-gate.mjs'].every((n) => names.has(n)) && !names.has('agent-roster.test.mjs'));

const REFUSED = {
  'a payload piped into agent-roster.mjs': `echo '{"tool_name":"TaskStop","tool_input":{"task_id":"a6eb8222d80efa278"}}' | node hooks/agent-roster.mjs`,
  'the sealed launcher with a redirect': `node "C:/Users/x/.claude/claude-kit-runtime/current/hooks/compat-run.mjs" agent-roster.mjs < p.json`,
  'an env prefix before the launcher': 'CLAUDE_PLUGIN_ROOT=x node hooks/compat-run.mjs agent-roster.mjs < p.json',
  'a backslash path': 'node D:\\kit\\hooks\\dispatch-guard.mjs < p.json',
  'node.exe': 'node.exe hooks/flush.mjs < p.json',
  'a check the shell group line stands for': 'node hooks/commit-gate.mjs < p.json',
  'the shell group itself': 'node hooks/shell-checks.mjs < p.json',
  'an escaped name': 'node hooks/agent-r\\oster.mjs < p.json',
  'bash -c': `bash -c "node hooks/agent-roster.mjs < p.json"`,
  'builds --run': 'builds --run "node hooks/flush.mjs"',
  'node -e importing the hook': `node -e "import('./hooks/agent-roster.mjs')"`,
  'node --import': 'node --import ./hooks/agent-roster.mjs x.mjs',
  'the hook run as the command': './hooks/agent-roster.mjs < p.json',
  'after a cd': 'cd D:/dev/kit && node hooks/agent-roster.mjs < p.json',
  'the hook that shares a CLI name, run from hooks/': 'node hooks/code-graph.mjs < p.json',
  'a bare name run from inside hooks/': 'cd hooks && node agent-roster.mjs < p.json',
  'a plain run of the entry a syntax check names': 'node hooks/dispatch-guard.mjs',
  'a syntax check chained to a run': 'node --check hooks/dispatch-guard.mjs && node hooks/dispatch-guard.mjs',
  'a syntax check piped from another command': 'echo x | node --check hooks/dispatch-guard.mjs',
  'a syntax check with a redirect': 'node --check hooks/dispatch-guard.mjs < p.json',
  'a syntax check of two files': 'node --check hooks/dispatch-guard.mjs hooks/flush.mjs',
  'a syntax check behind an env prefix': 'CLAUDE_PLUGIN_ROOT=x node --check hooks/dispatch-guard.mjs',
  'a syntax check with an --import module': 'node --check --import ./hooks/agent-roster.mjs hooks/dispatch-guard.mjs',
  'a syntax check with -e code': `node --check -e "import('./hooks/dispatch-guard.mjs')"`,
  'node -c, not the exact --check': 'node -c hooks/dispatch-guard.mjs',
  'a syntax check inside bash -c': 'bash -c "node --check hooks/dispatch-guard.mjs"',
  'a kit note piped into a hook': 't notes KIT-T1 "a note" | node hooks/agent-roster.mjs',
  'a kit note whose prose names a hook, piped into a hook': 't notes KIT-T1 "orient.mjs runs; flush.mjs too" | node hooks/agent-roster.mjs',
  'a hook run inside a substitution in a kit note (KIT-T2022)': 't notes KIT-T1 "$(node hooks/agent-roster.mjs < p.json)"',
  'a hook run inside a backtick substitution in a kit note': 'cap bug "seen: `node hooks/flush.mjs < p.json`" --project claude-kit',
  'a hook run inside a substitution nested in another': 't notes KIT-T1 "count: $(wc -l <<< "$(node hooks/orient.mjs < p.json)")"',
  'a hook run inside a bare substitution': 'echo $(node hooks/agent-roster.mjs < p.json)',
  'a hook run inside an input process substitution (KIT-T2029)': 'cat <(node hooks/agent-roster.mjs < p.json)',
  'a hook run inside an output process substitution': 'tee >(node hooks/flush.mjs) < p.json',
  'a hook run inside a process substitution nested in a quoted substitution': 't notes KIT-T1 "$(cat <(node hooks/orient.mjs < p.json))"',
};
for (const [name, command] of Object.entries(REFUSED)) {
  const r = gate(command);
  check(`a subagent is refused: ${name}`, r.status === 2 && /hook-entry-run/.test(r.stderr), `${command} -> ${r.status}`);
}
const routed = gate('echo {} | node hooks/agent-roster.mjs').stderr;
check('KIT-T1650: the block names the hook\'s own test file first, before the why',
  routed.indexOf('Instead, run its test file by name: `node hooks/agent-roster.test.mjs') > 0 && routed.indexOf('Instead, run its test file') < routed.indexOf('Why:'), routed);
check('KIT-T1650: an entry it cannot name still gets the test-file route', /node hooks\/<name>\.test\.mjs/.test(gate('node hooks/agent-r\\oster.mjs < p.json').stderr));
const ps = gate('Get-Content p.json | node hooks\\agent-roster.mjs', { tool: 'PowerShell' });
check('a subagent is refused: a PowerShell pipe', ps.status === 2 && /hook-entry-run/.test(ps.stderr));

const PASSED = [
  'node hooks/agent-roster.test.mjs',
  'node hooks/task-stop-roster.test.mjs',
  'node hooks/agent-roster.test.mjs > out.txt 2>&1',
  'node hooks/agent-roster.test.mjs > out.txt 2>&1; echo "exit=$?"',
  "cd D:/dev/kit && timeout 170 node hooks/agent-roster.test.mjs 2>&1 | grep -E 'FAIL|passed|not ok'",
  'git add -- hooks/agent-roster.mjs hooks/flush.mjs',
  'git diff -- hooks/dispatch-guard.mjs',
  'q code "node hooks/agent-roster.mjs"',
  'echo node hooks/agent-roster.mjs',
  'node scripts/code-graph.mjs --query importers-of hooks/agent-roster.mjs',
  'wc -l hooks/agent-roster.mjs',
  'npm run publish:runtime',
  'node --check hooks/dispatch-guard.mjs',
  'node --check "D:/dev/kit/hooks/agent-roster.mjs"',
  'node.exe --check hooks\\flush.mjs',
  't notes KIT-T2016 "Registration: the orientation runs on every source; gate-digest.mjs has the compact matcher; orient.mjs has none."',
  't notes KIT-T2016 "Registration: orient.mjs has no matcher; gate-digest.mjs has matcher compact." 2>&1 | tail -1',
  'cap bug "the gate refused: node hooks/agent-roster.mjs < p.json was only quoted text" --project claude-kit',
  "t notes KIT-T2022 'the gap: $(node hooks/agent-roster.mjs < p.json) inside a quoted note was not refused'",
  't notes KIT-T2022 "the gap: \\$(node hooks/agent-roster.mjs < p.json) inside a quoted note"',
  't notes KIT-T1 "orient.mjs is $(wc -l < hooks/orient.mjs) lines; gate-digest.mjs runs on compact"',
  't notes KIT-T1 "tests: $(node hooks/orient.test.mjs 2>&1 | tail -1)"',
  'diff <(git show HEAD:hooks/orient.mjs) hooks/orient.mjs',
  'tee >(wc -l) < hooks/flush.mjs',
  't notes KIT-T2029 "the gap: cat <(node hooks/agent-roster.mjs < p.json) was not refused"',
  "t notes KIT-T2029 'the gap: tee >(node hooks/flush.mjs) was not refused'",
  'echo the form \\<\\(node hooks/agent-roster.mjs\\) is a process substitution',
];
for (const command of PASSED) check(`a subagent's command passes: ${command}`, gate(command).status === 0, String(gate(command).stderr).slice(0, 200));
// KIT-T2153: a line refused only because it cannot be read says so, names the part and gives the working form.
const unread = gate('node hooks/agent-roster.test.mjs; echo "exit=${PIPESTATUS[0]}"');
check('an unreadable line is still refused', unread.status === 2 && /hook-entry-run/.test(unread.stderr), `${unread.status}`);
check('its block says it could not be read, names the part and gives echo "exit=$?"',
  unread.stderr.includes('could not be read at `${PIPESTATUS[0]}`') && unread.stderr.includes('echo "exit=$?"') && !unread.stderr.includes('runs a kit hook entry point'), unread.stderr);
check('a line left with an open quote says that', /could not be read at a quote left open/.test(gate('echo "abc').stderr));
check('an unreadable line that also plainly runs a hook still says it runs one', /runs a kit hook entry point/.test(gate('node hooks/flush.mjs; echo ${X[0]}').stderr));

// KIT-T2103: a heredoc whose body is a plain node or python script runs no hook; one whose body spawns or imports an entry, whose
// command line names one, or that is not a proven-inert script (a cat or tee heredoc, a shell body) is still refused.
const SPAWN_BODY = "import { spawnSync } from 'node:child_process';\nspawnSync(process.execPath, ['D:/kit/hooks/orient.mjs'], { input: '{}' });";
const HEREDOC_PASSED = {
  'node reading a heredoc script': "node - <<'EOF'\nconsole.log(1 + 2);\nEOF",
  'node with a bare heredoc': "node <<'EOF'\nconst plan = [1, 2];\nconsole.log(plan.length);\nEOF",
  'a script that names hook files as plain strings': "node <<'EOF'\nconst hooks = ['orient.mjs', 'flush.mjs'];\nconsole.log(hooks.length);\nEOF",
  'a script that reads a hook file': "node <<'EOF'\nimport { readFileSync } from 'node:fs';\nconsole.log(readFileSync('hooks/orient.mjs', 'utf8').split('\\n').length);\nEOF",
  'a script file written by cat from an inert body, then run': "cat > target/count.mjs <<'EOF'\nconsole.log('plan');\nEOF\nnode target/count.mjs",
  'a python heredoc script': "python - <<'EOF'\nprint(1 + 2)\nEOF",
  'a heredoc script with an unquoted delimiter and nothing to expand': "node - <<EOF\nconsole.log(1);\nEOF",
  'a heredoc script then a read-only command': "node - <<'EOF'\nconsole.log(1);\nEOF\ngit status --short",
};
for (const [name, command] of Object.entries(HEREDOC_PASSED)) check(`a subagent's command passes (KIT-T2103): ${name}`, gate(command).status === 0, String(gate(command).stderr).slice(0, 300));
const HEREDOC_REFUSED = {
  'a heredoc script that spawns a hook': `node - <<'EOF'\n${SPAWN_BODY}\nEOF`,
  'a script file written by cat that spawns a hook, then run': `cat > target/p.mjs <<'EOF'\n${SPAWN_BODY}\nEOF\nnode target/p.mjs`,
  'a heredoc script that imports a hook': "node <<'EOF'\nawait import('./hooks/agent-roster.mjs');\nEOF",
  'a command that names a hook, fed by a heredoc': "node hooks/agent-roster.mjs <<'EOF'\n{}\nEOF",
  'a hook run after a plain heredoc script': "node - <<'EOF'\nconsole.log(1);\nEOF\nnode hooks/flush.mjs < p.json",
  'a script file written by cat whose body is a shell script, then run': "cat > target/x.mjs <<'EOF'\nnode hooks/agent-roster.mjs < p.json\nEOF\nbash target/x.mjs",
  'a data heredoc into a file that is no script': "cat > target/plan.txt <<EOF\nit's\nEOF\necho $(date)",
  'a command line a cat heredoc could pipe into a shell': "cat <<'EOF' | bash\nnode hooks/agent-roster.mjs < p.json\nEOF",
  'a shell heredoc that runs a hook': "bash <<'EOF'\nnode hooks/agent-roster.mjs < p.json\nEOF",
  'a heredoc script with a substitution that runs a hook': "node - <<EOF\nconsole.log('$(node hooks/orient.mjs < p.json)');\nEOF",
};
for (const [name, command] of Object.entries(HEREDOC_REFUSED)) {
  const r = gate(command);
  check(`a subagent is refused (KIT-T2103): ${name}`, r.status === 2 && /hook-entry-run/.test(r.stderr), `${r.status} ${r.stderr.slice(0, 200)}`);
}
const scratch = join(repo, 'target', 'probe');
mkdirSync(scratch, { recursive: true });
const probe = (name, body) => { writeFileSync(join(scratch, name), body); return `node target/probe/${name}`; };
const SPAWNING = {
  'a scratch script that spawns a hook with a payload': probe('spawns.mjs', "import { spawnSync } from 'node:child_process';\nspawnSync(process.execPath, ['D:/kit/hooks/orient.mjs'], { input: '{}' });\n"),
  'a scratch script that names the hooks folder and the entry apart': probe('apart.mjs', "import { spawnSync } from 'node:child_process';\nconst HOOKS = 'D:/kit/hooks';\nconst run = (n) => spawnSync('node', [`${HOOKS}/${n}`], { input: '{}' });\nrun('gate-digest.mjs');\n"),
  'a scratch script that runs a hook through the test harness': probe('harness.mjs', "import { hook } from '../../hooks/test-harness.mjs';\nhook('orient.mjs', {}, '.');\n"),
};
for (const [name, command] of Object.entries(SPAWNING)) {
  const r = gate(command);
  check(`a subagent is refused (KIT-T2018): ${name}`, r.status === 2 && /hook-entry-run/.test(r.stderr) && /spawns a kit hook entry point/.test(r.stderr), `${command} -> ${r.status} ${r.stderr.slice(0, 200)}`);
}
const SCRIPTS_PASSED = {
  'a scratch runner of test files': probe('runner.mjs', "import { spawnSync } from 'node:child_process';\nfor (const n of ['orient', 'flush']) spawnSync('node', [`hooks/${n}.test.mjs`]);\n"),
  'a scratch script that imports a hooks/lib function': probe('measure.mjs', "import { fitOrientation } from '../../hooks/lib/orient-budget.mjs';\nconsole.log(fitOrientation('x').text);\n"),
  'a scratch script that spawns git, naming no entry': probe('git.mjs', "import { execFileSync } from 'node:child_process';\nexecFileSync('git', ['log', '--', 'hooks/README.md']);\n"),
  'a kit script outside any scratch folder (claims spawns its own helpers)': `node "${fileURLToPath(new URL('../../scripts/claims.mjs', import.meta.url))}" --list`,
};
for (const [name, command] of Object.entries(SCRIPTS_PASSED)) check(`a subagent's command passes (KIT-T2018): ${name}`, gate(command).status === 0, String(gate(command).stderr).slice(0, 200));

check('the main thread may run a hook by hand', gate('node hooks/dispatch-guard.mjs < p.json', { agent: '' }).status === 0);
check('negative control: the matcher alone says a test file runs no hook', !runsHookEntry('node hooks/agent-roster.test.mjs', 'Bash') && runsHookEntry('node hooks/agent-roster.mjs', 'Bash'));

console.log(fails ? `\nhook-entry-run: ${fails} failed` : '\nhook-entry-run: all pass');
process.exit(fails ? 1 : 0);

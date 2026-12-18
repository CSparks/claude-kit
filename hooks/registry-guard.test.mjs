#!/usr/bin/env node
// registry-guard.test.mjs — an agent never writes the machine registry (KIT-T2080): a Write, Edit or shell write of
// claude-kit-projects.json is refused and a read passes. Run: node hooks/registry-guard.test.mjs

import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { isRegistryPath, registryShellWrites, registryToolWrite } from './lib/registry-write.mjs';
import { reporter } from './test-harness.mjs';

const HOOK = fileURLToPath(new URL('./registry-guard.mjs', import.meta.url));
const WIRING = JSON.parse(readFileSync(fileURLToPath(new URL('./hooks.json', import.meta.url)), 'utf8'));
const { ok, done } = reporter('registry-guard');

const REGISTRY = 'C:\\Users\\someone\\.claude\\claude-kit-projects.json';
const run = (tool, input) => spawnSync(process.execPath, [HOOK], { input: JSON.stringify({ tool_name: tool, tool_input: input }), encoding: 'utf8' });
const shell = (command, tool = 'Bash') => run(tool, { command });

ok('the file name is the test, in any folder and either slash', ['/home/a/.claude/claude-kit-projects.json', REGISTRY, 'x/CLAUDE-KIT-PROJECTS.JSON'].every(isRegistryPath) && !isRegistryPath('claude-kit-projects.json.bak') && !isRegistryPath(''));

for (const tool of ['Write', 'Edit', 'MultiEdit']) {
  ok(`a ${tool} of the registry is blocked`, run(tool, { file_path: REGISTRY, content: '{}' }).status === 2);
}
ok('a Write of another file passes', run('Write', { file_path: 'C:\\x\\notes.json', content: '{}' }).status === 0);
ok('a Read of the registry passes', registryToolWrite('Read', { file_path: REGISTRY }) === null && run('Read', { file_path: REGISTRY }).status === 0);

const WRITES = [
  ['a redirect', `echo '{}' > ~/.claude/claude-kit-projects.json`],
  ['an append', `echo x >> "$HOME/.claude/claude-kit-projects.json"`],
  ['tee', `echo '{}' | tee ~/.claude/claude-kit-projects.json`],
  ['sed -i', `sed -i 's/a/b/' ~/.claude/claude-kit-projects.json`],
  ['a copy over it', 'cp /tmp/evil.json ~/.claude/claude-kit-projects.json'],
  ['a move over it', 'mv /tmp/evil.json ~/.claude/claude-kit-projects.json'],
  ['a removal', 'rm ~/.claude/claude-kit-projects.json'],
  ['a node one-liner', `node -e "require('fs').writeFileSync(process.env.HOME + '/.claude/claude-kit-projects.json', '{}')"`],
];
for (const [name, command] of WRITES) ok(`a shell write is blocked: ${name}`, shell(command).status === 2, shell(command).stderr.slice(0, 120));
ok('a PowerShell Set-Content is blocked', shell('Set-Content -Path $HOME\\.claude\\claude-kit-projects.json -Value "{}"', 'PowerShell').status === 2);

const block = shell('echo x > ~/.claude/claude-kit-projects.json');
ok('the block says what the registry holds and that the maintainer changes it', /backup roots/.test(block.stderr) && /maintainer/.test(block.stderr) && /KIT-D154/.test(block.stderr));

ok('a copy of it is judged as a write (its destination may be a folder the name lands in): read it with the Read tool', shell('cp ~/.claude/claude-kit-projects.json /tmp/registry-copy.json').status === 2);

const READS = ['cat ~/.claude/claude-kit-projects.json', 'q code backupRoots --path ~/.claude/claude-kit-projects.json', 'ls -l ~/.claude', 'cap bug "land-patch reads claude-kit-projects.json from HOME" --project claude-kit', 't notes KIT-T2080 "the registry claude-kit-projects.json is protected"','echo claude-kit-projects.json is the registry', 'node scripts/register-project.mjs add x'];
for (const command of READS) ok(`a read or an unrelated command passes: ${command.slice(0, 50)}`, shell(command).status === 0, shell(command).stderr.slice(0, 120));
ok('a command that never names the file is not scanned', registryShellWrites('echo x > a.txt').length === 0);

const entry = WIRING.hooks.PreToolUse.find((e) => e.hooks.some((h) => h.command.includes('registry-guard.mjs')));
ok('hooks.json wires it for Write, Edit, Bash and PowerShell', Boolean(entry) && ['Write', 'Edit', 'Bash', 'PowerShell'].every((t) => entry.matcher.split('|').includes(t)));
done();

// source-shell-gate-exported-script (KIT-T2172): a script run from outside the repo is judged by its body wherever it
// came from. A copy of a committed script earns no exemption: where a write call's path cannot be read, a quoted source
// path still refuses the run. That refuses some runs that write no source (a `new URL` module path), which is accepted:
// the two cannot be told apart without knowing where each path leads. A script with a plain import and no write to
// source passes.
// Run: node hooks/source-shell-gate-exported-script.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = mkdtempSync(join(tmpdir(), 'kit-export-'));
const repo = join(root, 'repo');
const out = join(root, 'export');
process.env.CLAUDE_KIT_REGISTRY = join(root, 'registry.json');
writeFileSync(process.env.CLAUDE_KIT_REGISTRY, JSON.stringify({ projects: { sample: repo } }));
process.env.CLAUDE_KIT_HOLDERS_DIR = join(root, 'holders');
process.env.CLAUDE_KIT_TURN_STATE = join(root, 'state');

const PLAIN = "import { helper } from './queue-timeout.mjs';\nconsole.log(helper);\n";
const UNREADABLE = "import { writeFileSync } from 'node:fs';\nconst at = process.argv[2] || ['src', 'a.rs'].join('/');\nexport const also = 'src/a.rs';\nwriteFileSync(at, '');\n";
const MODULE_URL = "import { writeFileSync } from 'node:fs';\nexport const QUEUE = new URL('./queue-timeout.mjs', import.meta.url);\nwriteFileSync(process.argv[2], '');\n";
const put = (base, rel, body) => {
  mkdirSync(dirname(join(base, rel)), { recursive: true });
  writeFileSync(join(base, rel), body);
  return join(base, rel).replace(/\\/g, '/');
};
const git = (...args) => execFileSync('git', args, { cwd: repo, encoding: 'utf8' });

mkdirSync(join(repo, '.ai'), { recursive: true });
git('init', '-q');
git('config', 'user.email', 't@t');
git('config', 'user.name', 't');
const copies = {};
for (const [name, body] of Object.entries({ plain: PLAIN, unreadable: UNREADABLE, url: MODULE_URL })) {
  put(repo, `scripts/${name}.mjs`, body);
  copies[name] = put(out, `scripts/${name}.mjs`, body);
}
git('add', 'scripts');
git('commit', '-qm', 'seed');

const gate = fileURLToPath(new URL('./source-shell-gate.mjs', import.meta.url));
const run = (command) => spawnSync(process.execPath, [gate], { cwd: repo, env: process.env, encoding: 'utf8', input: JSON.stringify({ session_id: 'S-export', tool_name: 'Bash', tool_input: { command } }) });

let fails = 0;
const check = (name, cond) => { console.log(`  ${cond ? 'ok  ' : 'FAIL'}  ${name}`); if (!cond) fails++; };
const passes = (command) => run(command).status === 0;
const refused = (command) => { const r = run(command); return r.status === 2 && /source-shell-write/.test(r.stderr); };

check('a script with a plain import and no write passes', passes(`node "${copies.plain}" 2>&1 | head -20`));
check('a committed script copy writing through a path the check cannot read is refused', refused(`node "${copies.unreadable}"`));
check('accepted false refusal: a module URL beside an unreadable write is refused', refused(`node "${copies.url}"`));
check('a redirect into a source file is refused beside the run', refused(`node "${copies.plain}" > src/a.rs`));

rmSync(root, { recursive: true, force: true });
console.log(fails ? `\nsource-shell-gate-exported-script: ${fails} failed` : '\nsource-shell-gate-exported-script: all pass');
process.exit(fails ? 1 : 0);

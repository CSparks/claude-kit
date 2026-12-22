// source-shell-gate-exported-script (KIT-T2172): running a byte copy of a committed script from a scratch export is no
// hand write, though the script names relative source files; a real shell write stays refused, and so does the same run of
// an edited copy, a hand-written scratch script, or a copy standing at another path.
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

const SCRIPT = `import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
export const QUEUE = new URL('./queue-timeout.mjs', import.meta.url);
const dir = mkdtempSync(join(tmpdir(), 'x-'));
writeFileSync(join(dir, 'probe.mjs'), '');
`;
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
git('config', 'core.autocrlf', 'true');
const WRITER = "import { writeFileSync } from 'node:fs';\nwriteFileSync('src/a.rs', '');\n";
put(repo, 'scripts/queue.test.mjs', SCRIPT);
put(repo, 'scripts/writer.mjs', WRITER);
git('add', 'scripts');
git('commit', '-qm', 'seed');

const exported = put(out, 'scripts/queue.test.mjs', SCRIPT.replace(/\n/g, '\r\n'));
const edited = put(out, 'edited/scripts/queue.test.mjs', `${SCRIPT}writeFileSync('src/a.rs', '');\n`);
const written = put(out, 'scratch.mjs', SCRIPT);
const writer = put(out, 'scripts/writer.mjs', WRITER);

const gate = fileURLToPath(new URL('./source-shell-gate.mjs', import.meta.url));
const other = join(root, 'other');
mkdirSync(join(other, '.ai'), { recursive: true });
execFileSync('git', ['init', '-q'], { cwd: other });
const run = (command, cwd = repo) => spawnSync(process.execPath, [gate], { cwd, env: process.env,encoding: 'utf8', input: JSON.stringify({ session_id: 'S-export', tool_name: 'Bash', tool_input: { command } }) });

let fails = 0;
const check = (name, cond) => { console.log(`  ${cond ? 'ok  ' : 'FAIL'}  ${name}`); if (!cond) fails++; };
const passes = (command) => run(command).status === 0;
const refused = (command) => { const r = run(command); return r.status === 2 && /source-shell-write/.test(r.stderr); };

check('the run of an exported committed script passes', passes(`node "${exported}" 2>&1 | head -20`));
check('it passes from another repo too: the registry names the repo that holds it', run(`node "${exported}"`, other).status === 0);
check('an exported committed script whose write names a source file is still refused', refused(`node "${writer}"`));
check('the same run of an edited copy is refused', refused(`node "${edited}"`));
check('a scratch script with that body at a path no commit holds is refused', refused(`node "${written}"`));
check('a shell redirect into a source file is still refused beside the run', refused(`node "${exported}" > src/a.rs`));
check('a heredoc into a source file is still refused', refused("cat > scripts/queue.test.mjs <<'EOF'\nx\nEOF"));

rmSync(root, { recursive: true, force: true });
console.log(fails ? `\nsource-shell-gate-exported-script: ${fails} failed` : '\nsource-shell-gate-exported-script: all pass');
process.exit(fails ? 1 : 0);

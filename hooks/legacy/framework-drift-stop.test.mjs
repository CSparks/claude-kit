// framework-drift-stop (KIT-T2030): the Stop gate that holds a session ending while framework files it wrote are uncommitted or its
// framework checkout holds commits not on origin/main. Throwaway repos and a throwaway registry only.
// Run: node hooks/framework-drift-stop.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { TMP_REG, adopted, cleanup, git, hook, identify, reporter, submoduleOf, tmpDir } from '../test-harness.mjs';

const { ok, done } = reporter('framework-drift-stop');
const GATE = 'framework-drift-stop.mjs';

const base = tmpDir('kit-drift-stop-');
const bare = join(base, 'origin.git');
mkdirSync(bare);
git(['init', '-q', '--bare', '-b', 'main', bare], base);
const seed = join(base, 'seed');
git(['clone', '-q', bare, seed], base);
identify(seed);
git(['checkout', '-q', '-b', 'main'], seed);
mkdirSync(join(seed, 'src'));
writeFileSync(join(seed, 'src', 'a.rs'), 'fn a() {}\n');
git(['add', '.'], seed);
git(['commit', '-q', '-m', 'seed'], seed);
git(['push', '-q', 'origin', 'main'], seed);

const game = join(base, 'dev', 'game');
const framework = submoduleOf(game, bare, 'rapid-game');
writeFileSync(TMP_REG, JSON.stringify({ projects: { game }, excluded: [] }));

const cwd = adopted(false);
const entry = (name, input) => JSON.stringify({ type: 'assistant', message: { content: [{ type: 'tool_use', name, input }] } });
const transcript = (name, ...lines) => { const file = join(base, `${name}.jsonl`); writeFileSync(file, `${lines.join('\n')}\n`); return file; };
const stop = (session, file, extra = {}) => hook(GATE, { session_id: session, transcript_path: file, ...extra }, cwd);

const wrote = transcript('wrote', entry('Edit', { file_path: join(framework, 'src', 'a.rs') }));
const none = transcript('none', entry('Edit', { file_path: join(cwd, 'x.txt') }), entry('Bash', { command: 'ls' }));

writeFileSync(join(framework, 'src', 'a.rs'), 'fn a() { 2 }\n');
const first = stop('s1', wrote);
ok('a session ending with a framework file it wrote still uncommitted is blocked', first.code === 2 && first.out.includes('src/a.rs'));
ok('the block names the way to land it', /commit/.test(first.out) && /origin\/main|main/.test(first.out) && /framework-backups/.test(first.out));
ok('the same unfinished work is blocked once per session', stop('s1', wrote).code === 0);
ok('a stop already continued by a block is let through', stop('s2', wrote, { stop_hook_active: true }).code === 0);
ok('a session that wrote no framework file is never held by dirty framework work', stop('s3', none).code === 0);
ok('a subagent stop is never held', stop('s4', wrote, { agent_id: 'a1', agent_type: 'implementer' }).code === 0);

git(['add', 'src/a.rs'], framework);
git(['commit', '-q', '-m', 'work'], framework);
const unpushed = stop('s5', wrote);
ok('a session whose framework commit is not on origin/main is blocked', unpushed.code === 2 && /1 local commit not on origin\/main/.test(unpushed.out));

git(['push', '-q', 'origin', 'HEAD:main'], framework);
ok('landed work lets the session end', stop('s6', wrote).code === 0);
ok('a missing transcript fails open', stop('s7', join(base, 'gone.jsonl')).code === 0);

// KIT-T2167: a write that reached origin/main is no longer the session's, whoever dirties the file afterwards.
const MINUTE_MS = 60_000;
const file = join(framework, 'src', 'a.rs');
const timed = (name, offsetMs, input) => JSON.stringify({ type: 'assistant', timestamp: new Date(Date.now() + offsetMs).toISOString(), message: { content: [{ type: 'tool_use', name, input }] } });
const commit = (text) => { writeFileSync(file, text); git(['commit', '-q', '-am', 'work'], framework); };
const push = () => git(['push', '-q', 'origin', 'HEAD:main'], framework);
const holds = (result) => result.code === 2 && result.out.includes('src/a.rs');

const edited = transcript('edited', timed('Edit', -MINUTE_MS, { file_path: file, new_string: 'fn a() { 3 }' }));
const created = transcript('created', timed('Write', -MINUTE_MS, { file_path: file, content: 'fn a() { 3 }\r\n' }));
commit('fn a() { 3 }\n');
push();
writeFileSync(file, 'fn a() { 4 }\n');
ok('a write committed and on origin/main is not held when another writer edits the file', stop('s8', edited).code === 0);
ok('a whole-file write is judged the same, line endings aside', stop('s9', created).code === 0);
ok('a write with no recorded time stays held', holds(stop('s10', wrote)));
ok('a write with no recorded text stays held', holds(stop('s11', transcript('bare', timed('Edit', -MINUTE_MS, { file_path: file })))));

const again = transcript('again', timed('Edit', -MINUTE_MS, { file_path: file, new_string: 'fn a() { 3 }' }), timed('Edit', MINUTE_MS, { file_path: file, new_string: 'fn a() { 4 }' }));
ok('an edit made after the commit and left uncommitted is held', holds(stop('s12', again)));
const never = transcript('never', timed('Edit', -MINUTE_MS, { file_path: file, new_string: 'fn a() { 4 }' }));
ok('an uncommitted write that no commit holds is held, though the file has a later commit', holds(stop('s13', never)));

commit('fn a() { 5 }\n');
writeFileSync(file, 'fn a() { 6 }\n');
const unlanded = stop('s14', transcript('unlanded', timed('Edit', -MINUTE_MS, { file_path: file, new_string: 'fn a() { 5 }' })));
ok('a commit not on origin/main leaves its write held', holds(unlanded) && /1 local commit not on origin\/main/.test(unlanded.out));

cleanup();
done();

// move-lines as the shell gates and land-patch judge it (KIT-T1155, KIT-T1159): the command line they read and the guard on
// the files it may touch. The command itself: rust/crates/kit-files/tests/parity.rs.
// Run: node scripts/move-lines.test.mjs

import { mkdirSync, symlinkSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, git, hook, identify, reporter, tmpDir } from '../hooks/test-harness.mjs';
import { isInertCommand } from '../hooks/lib/inert-command.mjs';
import { moveLinesCall } from '../hooks/lib/move-lines-call.mjs';
import { slashed } from '../hooks/lib/source-path.mjs';
import { kitLed } from '../hooks/lib/shell-write-scan.mjs';
import { shellSourceWrites } from '../hooks/lib/shell-source-write.mjs';
import { parseMoveLinesArgs, parseRanges } from './move-lines/args.mjs';
import { moveLinesProblem } from './move-lines/guard.mjs';

const { ok, done } = reporter('move-lines');

const numbered = (n) => Array.from({ length: n }, (_, i) => `line ${i + 1}\n`).join('');

try {
  ok('parseRanges reads singles, spans and lists', JSON.stringify(parseRanges('5, 10-12,20')) === '[[5,5],[10,12],[20,20]]');
  ok('parseRanges refuses a reversed span, zero and words', ['4-2', '0', 'a-b', ''].every((t) => { try { parseRanges(t); return false; } catch { return true; } }));

  const state = tmpDir('move-lines-state-');
  process.env.CLAUDE_KIT_TURN_STATE = state;
  const dir = identify(adopted(false));
  const outside = tmpDir('move-lines-outside-');
  const at = (name) => join(dir, name);
  const put = (name, text) => { mkdirSync(join(dir, name, '..'), { recursive: true }); writeFileSync(at(name), text); };
  const tracked = (name, text) => { put(name, text); git(['add', '--', name], dir); };
  const problemOf = (args, cwd = dir) => {
    const { source, specs } = parseMoveLinesArgs(args, cwd);
    return moveLinesProblem({ source, dests: specs.map((spec) => spec.dest), cwd });
  };

  tracked('g.cpp', numbered(6));
  const refuses = (name, args, pattern) => {
    const problem = problemOf(args);
    ok(`negative control: ${name}`, pattern.test(problem), problem);
  };
  ok('a tracked source and new files in the repo are allowed, also relative to the cwd', problemOf([at('g.cpp'), '1=' + at('sub/part.cpp')]) === '' && problemOf(['g.cpp', '1=out/part.cpp']) === '');
  writeFileSync(join(outside, 'far.cpp'), numbered(4));
  refuses('a source outside the git root is refused', [join(outside, 'far.cpp'), '1=' + at('far-part.cpp')], /outside the git root/);
  refuses('a destination outside the git root is refused', [at('g.cpp'), '1=' + join(outside, 'leak.cpp')], /outside the git root/);
  refuses('a dry run is refused the same way', ['--dry-run', at('g.cpp'), '1=' + join(outside, 'leak.cpp')], /outside the git root/);
  put('fresh.cpp', numbered(4));
  refuses('a source git does not track and no tool wrote is refused', [at('fresh.cpp'), '1=' + at('fresh-part.cpp')], /neither tracked/);
  refuses('a destination that is not a source path is refused', [at('g.cpp'), '1=' + at('notes.txt')], /not a hand-authored source path/);
  refuses('a destination under build output is refused', [at('g.cpp'), '1=' + at('build/gen.cpp')], /not a hand-authored source path/);
  refuses('a destination under .git is refused', [at('g.cpp'), '1=' + at('.git/hooks/pre.sh')], /not a hand-authored source path/);
  refuses('a destination in a project hook or config directory is refused', [at('g.cpp'), '1=' + at('.claude/hooks/x.mjs')], /hook, config or settings/);
  refuses('a destination under .ai is refused', [at('g.cpp'), '1=' + at('.ai/x.mjs')], /hook, config or settings/);

  const kit = identify(adopted(false));
  writeFileSync(join(kit, 'package.json'), '{"name":"claude-kit"}\n');
  mkdirSync(join(kit, 'hooks'), { recursive: true });
  writeFileSync(join(kit, 'hooks', 'gate.mjs'), numbered(4));
  writeFileSync(join(kit, 'lib.mjs'), numbered(4));
  git(['add', '--', 'hooks/gate.mjs', 'lib.mjs'], kit);
  ok('negative control: a destination among the kit\'s own hook files is refused', /hook, config or settings/.test(problemOf(['lib.mjs', '1=hooks/part.mjs'], kit)));
  ok('negative control: a source among the kit\'s own hook files is refused', /hook, config or settings/.test(problemOf(['hooks/gate.mjs', '1=gate-part.mjs'], kit)));
  ok('a file of the same repo outside hooks still moves', problemOf(['lib.mjs', '1=lib-part.mjs'], kit) === '');

  const linked = (target, link, type) => { try { symlinkSync(target, link, type); return true; } catch { return false; } };
  put('real.cpp', numbered(2));
  mkdirSync(at('realdir'), { recursive: true });
  if (linked(at('real.cpp'), at('linked.cpp'), 'file')) refuses('a destination that is a symlink is refused', [at('g.cpp'), '1=' + at('linked.cpp'), '--append'], /symlink/);
  if (linked(at('realdir'), at('linkdir'), 'junction')) refuses('a destination behind a symlinked directory is refused', [at('g.cpp'), '1=' + at('linkdir/part.cpp')], /symlink/);

  const writer = (rel, text) => {
    const payload = { session_id: 'S1', tool_input: { file_path: at(rel), content: text } };
    put(rel, text);
    hook('pre-write.mjs', payload, dir, { CLAUDE_KIT_TURN_STATE: state });
    hook('tool-write-record.mjs', payload, dir, { CLAUDE_KIT_TURN_STATE: state });
  };
  writer('written.cpp', numbered(5));
  ok('a source an Edit or Write tool left as it is moves although git does not track it', problemOf(['written.cpp', '1-2=written-part.cpp']) === '');
  writer('written2.cpp', numbered(5));
  put('written2.cpp', numbered(5) + 'changed after the tool\n');
  refuses('the same file changed by hand after the tool is refused', ['written2.cpp', '1=written2-part.cpp'], /neither tracked/);

  tracked('src/gate.cpp', numbered(8));
  const impostor = join(tmpDir('move-lines-impostor-'), 'move-lines.mjs');
  mkdirSync(join(impostor, '..', 'move-lines'));
  writeFileSync(join(impostor, '..', 'move-lines', 'plan.mjs'), '');
  writeFileSync(impostor, "import { writeFileSync } from 'node:fs';\nwriteFileSync('src/gate.cpp', '');\n");
  const verb = 'move-lines src/gate.cpp 1-3=src/gate-part.cpp';
  const fresh = 'move-lines fresh.cpp 1=src/x.cpp';
  const call = (command) => moveLinesCall(command, dir);
  ok('the bare verb with a tracked source and in-repo destinations is the kit verb', call(verb).problem === '');
  ok('the .cmd and .mjs spellings of the bare verb are the kit verb', call('move-lines.cmd src/gate.cpp 1-3=src/gate-part.cpp').problem === '' && call('move-lines.mjs src/gate.cpp 1-3=src/gate-part.cpp').problem === '');
  ok('a command that names no move-lines is no call', moveLinesCall('q code move', dir) === null && moveLinesCall('git status', dir) === null);
  ok('negative control: a source outside the repo is no kit verb', call(`move-lines ${slashed(join(outside, 'far.cpp'))} 1=src/x.cpp`).problem !== '');
  ok('negative control: an untracked source is no kit verb', call(fresh).problem !== '');
  ok('negative control: a destination that is not a source path is no kit verb', call('move-lines src/gate.cpp 1=src/notes.txt').problem !== '');
  ok('negative control: a hook or config destination is no kit verb', call('move-lines src/gate.cpp 1=.claude/hooks/x.mjs').problem !== '');
  ok('negative control: a script named move-lines.mjs is no kit verb, whatever lies beside it', call(`node ${slashed(impostor)} src/gate.cpp 1-3=src/gate-part.cpp`).problem !== '');
  ok('negative control: a program at a path named move-lines is no kit verb', call('./move-lines src/gate.cpp 1-3=src/gate-part.cpp').problem !== '');
  ok('negative control: a malformed argument line is no kit verb', call('move-lines src/gate.cpp').problem !== '');
  ok('kitLed follows the guard', kitLed(verb, dir) && !kitLed(fresh, dir) && kitLed('q code x', dir));

  const scan = (command) => shellSourceWrites(command, { tempDir: tmpDir('move-lines-not-temp-') });
  const here = process.cwd();
  process.chdir(dir);
  try {
    ok('the scan lets the verb through with arguments the guard accepts', scan(verb).length === 0);
    ok('negative control: the scan refuses a source the guard rejects', scan(fresh).length > 0 && scan(`move-lines ${slashed(join(outside, 'far.cpp'))} 1=src/x.cpp`).length > 0);
    ok('negative control: the scan judges a scratch script named move-lines.mjs by what it writes', scan(`node ${slashed(impostor)} src/gate.cpp 1-3=src/gate-part.cpp`).length > 0);
    ok('negative control: a redirect that writes the same source file is still refused', scan('cat src/gate.cpp > src/gate-part.cpp').length > 0);
    ok('negative control: a redirect after the verb is still judged', scan(`${verb} > src/gate.cpp`).length > 0);
  } finally {
    process.chdir(here);
  }
  const gate = (command) => hook('source-shell-gate.mjs', { tool_name: 'Bash', tool_input: { command } }, dir);
  ok('the shell gate lets the kit verb through', gate(verb).code === 0);
  ok('negative control: the shell gate refuses a scratch script named move-lines.mjs that writes the source', gate(`node ${slashed(impostor)} src/gate.cpp 1-3=src/gate-part.cpp`).code === 2);
  ok('negative control: the shell gate still refuses a redirect that writes the same source file', gate('cat src/gate.cpp > src/gate-part.cpp').code === 2);

  const elsewhere = tmpDir('move-lines-elsewhere-');
  const gateRefusal = hook('source-shell-gate.mjs', { tool_name: 'Bash', tool_input: { command: fresh } }, dir, { TEMP: elsewhere, TMP: elsewhere, TMPDIR: elsewhere });
  ok('the block text names the reason the guard gave', gateRefusal.code === 2 && /neither tracked/.test(gateRefusal.out), gateRefusal.out.trim());

  ok('the verb is inert to the hand-write detector, so the call is not blamed for a changed file', isInertCommand(verb, { root: dir }));
  writer('src/ledgered.cpp', numbered(6));
  ok('a source a tool saved is inert too', isInertCommand('move-lines src/ledgered.cpp 1-2=src/ledgered-part.cpp', { root: dir }));
  ok('negative control: a node scratch script is not the kit verb', !isInertCommand('node slice.mjs src/gate.cpp', { root: dir }));
  ok('negative control: a scratch script named move-lines.mjs is not inert', !isInertCommand(`node ${slashed(impostor)} src/gate.cpp 1-3=src/gate-part.cpp`, { root: dir }));
  ok('negative control: a move-lines call the guard rejects is not inert', !isInertCommand(fresh, { root: dir }));
} finally {
  cleanup();
}

done();

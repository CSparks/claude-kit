// hand-write-detect and a published kit script that writes only the kit store (KIT-T1935): a file another writer changed
// in the project's tree during `node <runtime>/current/scripts/model-refresh.mjs` is not blamed on the call; a same-named
// script anywhere else, a runtime script that is not a store writer, a redirect into source and a plain hand write still block.
// Run: node hooks/hand-write-kit-runtime-script.test.mjs

import { mkdirSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';

import { ENV, cleanup, reporter, tmpDir } from './test-harness.mjs';
import { handWriteHarness } from './hand-write-harness.mjs';
import { isKitRuntimeScript } from './lib/kit-runtime-script.mjs';

const { ok, done } = reporter('hand-write-kit-runtime-script');

const runtime = tmpDir('kit-runtime-');

try {
  ENV.CLAUDE_KIT_RUNTIME = runtime;
  const published = join(runtime, 'abc1234');
  const scriptsDir = join(published, 'scripts');
  mkdirSync(scriptsDir, { recursive: true });
  for (const name of ['model-refresh.mjs', 'job-capability.mjs', 'restore-tree.mjs', 'q.mjs', 't.mjs', 'gate-strictness.mjs']) writeFileSync(join(scriptsDir, name), '// kit script\n');
  symlinkSync(published, join(runtime, 'current'), 'junction');
  const current = join(runtime, 'current', 'scripts');

  const elsewhere = tmpDir('kit-other-');
  mkdirSync(join(elsewhere, 'scripts'));
  writeFileSync(join(elsewhere, 'scripts', 'model-refresh.mjs'), '// not the kit\n');

  const { call, fresh, rewrite } = handWriteHarness();
  const OTHER_WRITER = "fs.writeFileSync(p, 'export const a = 9;\\n')";
  const blamed = (command, setup = () => {}) => {
    const d = fresh();
    setup(d);
    const r = call(d, 'S1', command, () => rewrite(d, OTHER_WRITER));
    return r.status === 2 && r.stderr.includes('src/a.mjs');
  };

  ok('model-refresh from the published current copy: another writer\'s change is not blamed', !blamed(`node "${join(current, 'model-refresh.mjs')}"`));
  ok('job-capability redate from the published current copy: not blamed', !blamed(`node "${join(current, 'job-capability.mjs')}" redate`));
  ok('the same script by its sha directory: not blamed', !blamed(`node "${join(scriptsDir, 'model-refresh.mjs')}"`));
  ok('after a cd into the project: not blamed', !blamed(`cd . && node "${join(current, 'job-capability.mjs')}" redate 2026-12-14`));

  ok('NEGATIVE CONTROL: an unknown script in the project is blamed', blamed('node scratch.js'));
  ok('a project script named model-refresh.mjs is blamed', blamed('node scripts/model-refresh.mjs', (d) => {
    mkdirSync(join(d, 'scripts'));
    writeFileSync(join(d, 'scripts', 'model-refresh.mjs'), '// project script\n');
  }));
  ok('a model-refresh.mjs outside the runtime is blamed', blamed(`node "${join(elsewhere, 'scripts', 'model-refresh.mjs')}"`));
  ok('a path that climbs out of the runtime is blamed', blamed(`node "${current}/${relative(current, join(elsewhere, 'scripts', 'model-refresh.mjs')).replace(/\\/g, '/')}"`));
  ok('a runtime script that is no store writer is blamed', blamed(`node "${join(current, 'restore-tree.mjs')}"`));
  ok('a runtime store script redirected into source is blamed', blamed(`node "${join(current, 'model-refresh.mjs')}" > src/a.mjs`));
  ok('a runtime store script chained with a hand-writing script is blamed', blamed(`node "${join(current, 'model-refresh.mjs')}" && node scratch.js`));

  const refresh = join(current, 'model-refresh.mjs');
  for (const assignment of ['NODE_OPTIONS="--require ./x.js"', 'NODE_PATH=./x', 'NODE_REPL_EXTERNAL_MODULE=./x.js']) {
    ok(`${assignment.split('=')[0]} set before a runtime script is blamed`, blamed(`${assignment} node "${refresh}"`));
  }
  ok('an exported NODE_OPTIONS before a runtime script is blamed', blamed(`export NODE_OPTIONS="--require ./x.js" && node "${refresh}"`));
  ok('any leading assignment before a runtime script is blamed', blamed(`FOO=1 node "${refresh}"`));

  const preload = join(tmpDir('kit-preload-'), 'preload.cjs');
  writeFileSync(preload, '// preload\n');
  ENV.NODE_OPTIONS = `--require ${preload.replace(/\\/g, '/')}`;
  const preloaded = handWriteHarness();
  const blamedUnderPreload = (() => {
    const d = preloaded.fresh();
    const r = preloaded.call(d, 'S1', `node "${refresh}"`, () => preloaded.rewrite(d, OTHER_WRITER));
    return r.status === 2 && r.stderr.includes('src/a.mjs');
  })();
  delete ENV.NODE_OPTIONS;
  ok('a hook environment whose NODE_OPTIONS preloads code blames a runtime script call', blamedUnderPreload);

  const layoutFiles = [join(runtime, 'notasha', 'scripts'), join(published, 'sub', 'scripts'), join(`${runtime}-evil`, 'abc1234', 'scripts')];
  for (const dir of layoutFiles) {
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, 'model-refresh.mjs'), '// lookalike\n');
  }
  const [notSha, deeper, sibling] = layoutFiles.map((dir) => join(dir, 'model-refresh.mjs'));
  ok('a runtime folder that is no published copy is blamed', blamed(`node "${notSha}"`));
  ok('a script nested deeper than <copy>/scripts is blamed', blamed(`node "${deeper}"`));
  ok('a sibling folder named like the runtime is blamed', blamed(`node "${sibling}"`));
  ok('a lookalike copy resolves to no kit script', !isKitRuntimeScript(notSha, elsewhere, { CLAUDE_KIT_RUNTIME: runtime })
    && !isKitRuntimeScript(deeper, elsewhere, { CLAUDE_KIT_RUNTIME: runtime }) && !isKitRuntimeScript(sibling, elsewhere, { CLAUDE_KIT_RUNTIME: runtime }));

  const OPTIONS = '--require ./x.js';
  ok('a quoted-apart NODE_OPTIONS name is blamed', blamed(`N""ODE_OPTIONS="${OPTIONS}" node "${refresh}"`));
  ok('a backslash-split NODE_OPTIONS name is blamed', blamed(`NODE_\\OPTIONS="${OPTIONS}" node "${refresh}"`));
  ok('an export of a NODE_ name on its own segment is blamed', blamed(`export NODE_PATH=./x; node "${refresh}"`));
  ok('a variable built, then exported by expansion, is blamed', blamed(`a=NOD; b=E_OPTIONS; export "$a$b=${OPTIONS}"; node "${refresh}"`));
  ok('printf -v writing a built name is blamed', blamed(`a=NOD; printf -v "$a" %s x; node "${refresh}"`));
  ok('read into a built name is blamed', blamed(`a=NOD; read "$a" <<< x; node "${refresh}"`));
  ok('a trailing second segment is blamed', blamed(`node "${refresh}"; echo done`));
  ok('a leading second segment is blamed', blamed(`echo start; node "${refresh}"`));
  ok('CONTROL: the plain table check on its own is not blamed', !blamed(`node "${join(current, 'job-capability.mjs')}" table`));
  ok('CONTROL: cd then the store script is not blamed', !blamed(`cd . && node "${refresh}"`));

  ok('a kit verb under a NODE_OPTIONS assignment is blamed', blamed(`NODE_OPTIONS="${OPTIONS}" t show KIT-T1`));
  ok('a kit script under a NODE_ assignment is blamed', blamed(`NODE_PATH=./x node q.mjs code x`));
  ok('a kit verb after a built-name export is blamed', blamed(`a=NOD; export "$a"E_OPTIONS=1; t show KIT-T1`));
  ok('CONTROL: a kit verb on its own is not blamed', !blamed('t show KIT-T1'));
  ok('CONTROL: a kit script from the published copy is not blamed', !blamed(`node "${join(current, 'q.mjs')}" code x`) && !blamed(`node "${join(current, 'gate-strictness.mjs')}" mark x stopped y`));
  ok('KIT-T1948: a kit script name in the project is no kit script, whatever its directory says', blamed('node q.mjs code x') && blamed('node t.mjs show KIT-T1') && blamed('node gate-strictness.mjs mark x stopped y'));
  ok('KIT-T1948: a kit verb redirected into source is blamed', blamed('t show KIT-T1 > src/a.mjs') && blamed('gate-strictness mark x stopped y > src/a.mjs') && blamed('cap bug x > src/a.mjs'));
  ok('KIT-T1948: gate-strictness by its bare name is a kit verb', !blamed('gate-strictness mark x stopped y'));
  ok('a kit verb after any export is blamed', blamed('export FOO=1; t show KIT-T1'));

  const BYPASSES = [
    ['a brace-expanded NODE_ name', `export {NO,x}DE_OPTIONS=1; node "${refresh}"`],
    ['printf -v with an attached name', `printf -vNODE_OPTIONS %s x; node "${refresh}"`],
    ['declare of a non-literal name', `declare -x "$n=1"; t show KIT-T1`],
    ['typeset', 'typeset -x A=1; t show KIT-T1'],
    ['readonly', 'readonly A=1; t show KIT-T1'],
    ['local', 'local A=1; t show KIT-T1'],
    ['a PATH assignment before a kit verb', 'PATH=./evil:$PATH t show KIT-T1'],
    ['a BASH_ENV assignment before a kit verb', 'BASH_ENV=./evil.sh t show KIT-T1'],
    ['an LD_PRELOAD assignment before a kit script', 'LD_PRELOAD=./evil.so node q.mjs code x'],
    ['a function that shadows the verb', 't() { :; }; t show KIT-T1'],
    ['an alias that shadows the verb', 'alias t=./evil; t show KIT-T1'],
    ['an assignment before a broker client', 'PATH=./evil node wait.mjs'],
    ['a dot-sourced file before the runtime script', `. ./hook-env.sh; node "${refresh}"`],
    ['a dot-sourced file before a kit verb', '. ./hook-env.sh; t show KIT-T1'],
    ['a dot-sourced file chained before a kit verb', '. ./hook-env.sh && t show KIT-T1'],
    ['a dot-sourced file ahead of the call on one line', '. ./hook-env.sh node q.mjs code x'],
  ];
  for (const [name, command] of BYPASSES) ok(`${name} is blamed`, blamed(command));
  ok('CONTROL: a broker client on its own is not blamed', !blamed('node wait.mjs'));

  const env = { CLAUDE_KIT_RUNTIME: runtime, HOME: dirname(runtime) };
  const homeWord = `$HOME/${relative(dirname(runtime), join(current, 'job-capability.mjs')).replace(/\\/g, '/')}`;
  ok('a $HOME-spelled runtime path resolves', isKitRuntimeScript(homeWord, elsewhere, env));
  ok('an unresolved variable path does not', !isKitRuntimeScript('$KIT/scripts/model-refresh.mjs', elsewhere, env));
  ok('a script outside the configured runtime does not', !isKitRuntimeScript(join(current, 'model-refresh.mjs'), elsewhere, { CLAUDE_KIT_RUNTIME: tmpDir('kit-empty-runtime-') }));
} finally {
  rmSync(`${runtime}-evil`, { recursive: true, force: true });
  cleanup();
}

done();

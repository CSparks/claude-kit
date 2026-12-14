// hand-write-detect and a cp or mv whose landings are no source path (KIT-T1938): another writer's change to a source file
// during `ls && cp target/debug/probe.exe target/debug/probe-x.exe && ./target/debug/probe-x.exe assets` is not blamed on the
// call; a cp or mv that lands on a source path, a recursive copy and a plain hand write in the same line still block.
// Run: node hooks/hand-write-copy-landing.test.mjs

import { cleanup, reporter } from './test-harness.mjs';
import { handWriteHarness } from './hand-write-harness.mjs';

const { ok, done } = reporter('hand-write-copy-landing');

try {
  const { call, fresh, rewrite } = handWriteHarness();
  const OTHER_WRITER = "fs.writeFileSync(p, 'export const a = 9;\\n')";
  const blamed = (command) => {
    const d = fresh();
    const r = call(d, 'S1', command, () => rewrite(d, OTHER_WRITER));
    return r.status === 2 && r.stderr.includes('src/a.mjs');
  };

  const PROBE = 'ls -la target/debug/probe.exe && cp target/debug/probe.exe target/debug/probe-t210r4.exe && export RG_UNATTENDED=1 && timeout 160 ./target/debug/probe-t210r4.exe assets 2>&1 | tail -2';
  ok('the probe copy and run line is not blamed for another writer\'s change', !blamed(PROBE));
  ok('a cp to a plain file name outside source is not blamed', !blamed('cp notes.txt backup.txt'));
  ok('an mv to a non-source name is not blamed', !blamed('mv target/a.log target/b.log'));
  ok('several sources into a build directory are not blamed', !blamed('cp a.log b.log target/'));

  ok('NEGATIVE CONTROL: a cp onto a source file is blamed', blamed('cp notes.txt src/a.mjs'));
  ok('a cp into a source directory is blamed', blamed('cp b.mjs src'));
  ok('an mv onto a source file is blamed', blamed('mv notes.txt src/a.mjs'));
  ok('a recursive copy outside build output is blamed', blamed('cp -r assets assets2'));
  ok('a glob copy outside build output is blamed', blamed('cp notes/*.txt out'));
  ok('a recursive copy inside build output is not blamed', !blamed('cp -r target/debug target/debug2'));
  ok('a cp with a variable destination is blamed', blamed('cp notes.txt "$DEST"'));
  ok('a copy line holding a hand-writing script is blamed', blamed('cp notes.txt backup.txt && node scratch.js'));
  ok('a cp redirected into source is blamed', blamed('cp notes.txt backup.txt > src/a.mjs'));
} finally {
  cleanup();
}

done();

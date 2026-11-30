// test-run-phase.mjs — the phase of a held `cargo test` read off cargo's own stderr (KIT-T1673). Cargo compiles every selected
// target, prints `Finished`, then one `Running <target> (<binary>)` line per test binary it starts: from that line no compiler
// reads the sources, so the write hold on them can end. `Doc-tests <crate>` starts rustdoc, which compiles the doc tests from
// the crate's sources, so the hold comes back. The process-tree watch (build-phase.mjs) still runs beside this; this only makes
// the switch exact instead of waiting out its settle time.
//
//   watchTestOutput(stream, { write, onRunning, onCompiling }) -> forwards every chunk to `write` unchanged and calls
//     onRunning at the first `Running` line after compiling, onCompiling at a `Doc-tests` line; a line split across chunks
//     is read whole
//   testOutputPhase(line) -> 'running' | 'compiling' | ''   what one stderr line says

const ANSI = /\x1b\[[0-9;]*[A-Za-z]/g;
const TEST_BINARY_STARTED = /^\s*Running\s+(?!`)\S.*\(.+\)\s*$/;
const DOC_TESTS = /^\s*Doc-tests\s+\S/;

export function testOutputPhase(line) {
  const text = String(line).replace(ANSI, '');
  if (TEST_BINARY_STARTED.test(text)) return 'running';
  if (DOC_TESTS.test(text)) return 'compiling';
  return '';
}

export function watchTestOutput(stream, { write, onRunning, onCompiling }) {
  let partial = '';
  let phase = 'compiling';
  stream.on('data', (chunk) => {
    write(chunk);
    const lines = (partial + chunk).split(/\r?\n/);
    partial = lines.pop();
    for (const line of lines) {
      const seen = testOutputPhase(line);
      if (!seen || seen === phase) continue;
      phase = seen;
      (seen === 'running' ? onRunning : onCompiling)();
    }
  });
}

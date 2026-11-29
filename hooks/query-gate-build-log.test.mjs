// KIT-T1355, KIT-T1648: a grep, tail or head of a named log or build-output file is blocked with the Grep tool on that one
// file named FIRST (the searched pattern, else the test-log pattern, with -A), before "Nothing ran" and the q form; a source
// file's block stays as it was. Run: node hooks/query-gate-build-log.test.mjs

import { adopted, cleanup, hook, reporter } from './test-harness.mjs';

const { ok, done } = reporter('query-gate-build-log');

try {
  const dir = adopted(false);
  const verdict = (command) => hook('query-gate.mjs', { tool_name: 'Bash', tool_input: { command } }, dir);
  const LEAD = 'FIRST: the Grep tool on that one file';
  const grepFirst = (out) => out.indexOf(LEAD) >= 0 && out.indexOf(LEAD) < out.indexOf('Instead, call a tool');
  const before = (out, a, b) => out.indexOf(a) >= 0 && out.indexOf(a) < out.indexOf(b);

  const log = verdict('grep -n "error" target/spansbuild3-err.txt');
  ok('a grep of a build-output text file is still refused', log.code === 2 && /one-file-search/.test(log.out), log.out.trim());
  ok('its block leads with the Grep tool on that file, its pattern and -A, before the q form',
    grepFirst(log.out) && before(log.out, 'Grep tool: pattern "error", path "target/spansbuild3-err.txt", output_mode "content", -A 5', 'Exact equivalent'), log.out.trim());
  ok('its block prints the Grep line once', log.out.split('Grep tool: pattern').length === 2, log.out.trim());
  ok('its block still prints the exact q equivalent', /Exact equivalent:  .*code error --dir/.test(log.out), log.out.trim());

  const dotLog = verdict('grep error build.log');
  ok('a *.log file gets the same lead', dotLog.code === 2 && grepFirst(dotLog.out), dotLog.out.trim());

  const chained = verdict('cargo test -p x > target/t.txt 2>&1; grep FAIL target/t.txt');
  ok('KIT-T1648: a test log written and grepped in one call leads with the Grep form, before "Nothing ran"',
    chained.code === 2 && before(chained.out, 'Grep tool: pattern "FAIL", path "target/t.txt", output_mode "content", -A 5', 'Nothing ran'), chained.out.trim());

  const tailed = verdict('tail -n 40 target/t.txt');
  ok('KIT-T1648: a tail of a test log leads with the Grep form and the test-log pattern',
    tailed.code === 2 && grepFirst(tailed.out) && tailed.out.includes('Grep tool: pattern "FAIL|panicked|test result", path "target/t.txt", output_mode "content", -A 5'), tailed.out.trim());
  const tailChained = verdict('cargo test -p x > target/t.txt 2>&1; tail -n 40 target/t.txt');
  ok('KIT-T1648: a log written then tailed in one call leads with the Grep form, before "Nothing ran"',
    tailChained.code === 2 && before(tailChained.out, 'Grep tool: pattern "FAIL|panicked|test result"', 'Nothing ran'), tailChained.out.trim());

  const source = verdict('grep -n "fn main" src/main.rs');
  ok('negative control: a source file is still refused without the log lead', source.code === 2 && !source.out.includes(LEAD) && /Grep tool: pattern "fn main"/.test(source.out), source.out.trim());
  const headSource = verdict('head -n 20 src/main.rs');
  ok('negative control: a head of a source file leads with Read, not the test-log pattern', headSource.code === 2 && !headSource.out.includes(LEAD) && !headSource.out.includes('FAIL|panicked'), headSource.out.trim());
} finally {
  cleanup();
  done();
}

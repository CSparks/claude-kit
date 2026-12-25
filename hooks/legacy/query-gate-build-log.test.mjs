// KIT-T1355, KIT-T1648, KIT-D181: a grep, tail or head of a named log or build-output file is blocked with q code on that one
// file named FIRST (the searched pattern, else the test-log pattern, with -C), before "Nothing ran" and the exact equivalent; the
// block never names the Grep tool; a source file's block carries no log lead. Run: node hooks/query-gate-build-log.test.mjs

import { adopted, cleanup, hook, reporter } from '../test-harness.mjs';

const { ok, done } = reporter('query-gate-build-log');

try {
  const dir = adopted(false);
  const verdict = (command) => hook('query-gate.mjs', { tool_name: 'Bash', tool_input: { command } }, dir);
  const LEAD = 'FIRST: q code on that one file';
  const grepFirst = (out) => out.indexOf(LEAD) >= 0 && out.indexOf(LEAD) < out.indexOf('Read tool: file_path');
  const before = (out, a, b) => out.indexOf(a) >= 0 && out.indexOf(a) < out.indexOf(b);

  const log = verdict('grep -n "error" target/spansbuild3-err.txt');
  ok('a grep of a build-output text file is still refused', log.code === 2 && /one-file-search/.test(log.out), log.out.trim());
  ok('its block leads with q code on that file and its pattern, before the exact equivalent',
    grepFirst(log.out) && before(log.out, 'code error --dir target/spansbuild3-err.txt', 'Exact equivalent'), log.out.trim());
  ok('its block never names the Grep tool', !/Grep tool/.test(log.out), log.out.trim());
  ok('its block still prints the exact q equivalent', /Exact equivalent:  .*code error --dir/.test(log.out), log.out.trim());

  const dotLog = verdict('grep error build.log');
  ok('a *.log file gets the same lead', dotLog.code === 2 && grepFirst(dotLog.out), dotLog.out.trim());

  const chained = verdict('cargo test -p x > target/t.txt 2>&1; grep FAIL target/t.txt');
  ok('KIT-T1648: a test log written and searched in one call leads with the q code form, before "Nothing ran"',
    chained.code === 2 && before(chained.out, 'code FAIL --dir target/t.txt', 'Nothing ran'), chained.out.trim());

  const tailed = verdict('tail -n 40 target/t.txt');
  ok('KIT-T1648: a tail of a test log leads with the q code form and the test-log pattern',
    tailed.code === 2 && grepFirst(tailed.out) && tailed.out.includes("code 'FAIL|panicked|test result' --regex --dir target/t.txt -C 5"), tailed.out.trim());
  const tailChained = verdict('cargo test -p x > target/t.txt 2>&1; tail -n 40 target/t.txt');
  ok('KIT-T1648: a log written then tailed in one call leads with the q code form, before "Nothing ran"',
    tailChained.code === 2 && before(tailChained.out, "code 'FAIL|panicked|test result'", 'Nothing ran'), tailChained.out.trim());

  // KIT-T1690: an awk that numbers or trims the lines of a log (no pattern) is a line read: the Read tool with the range comes first.
  const numbered = verdict(`awk '{print NR": "substr($0,1,260)}' target/pin7-launch-release.txt | sed -n '20,70p'`);
  ok('KIT-T1690: the incident awk line read of a launch log is still refused', numbered.code === 2 && /one-file-search/.test(numbered.out), numbered.out.trim());
  ok('KIT-T1690: its block leads with the Read tool and the range the chain asked for, not the test-log q code form',
    /FIRST, a tool call of its own:\n  Read tool: file_path "target\/pin7-launch-release\.txt", offset 20, limit 51/.test(numbered.out) && !/FAIL\|panicked/.test(numbered.out), numbered.out.trim());
  const headed = verdict(`awk '{print substr($0,1,200)}' target/run.log | head -n 40`);
  ok('KIT-T1690: an awk trim of a log through head names offset 1, limit 40', /offset 1, limit 40/.test(headed.out), headed.out.trim());
  const searched = verdict(`awk '/error/' target/run.log`);
  ok('KIT-T1690 control: an awk pattern search of a log keeps the q code lead with its pattern', searched.code === 2 && /code error --regex --dir target\/run\.log/.test(searched.out) && !/reads lines of a log/.test(searched.out), searched.out.trim());

  const source = verdict('grep -n "fn main" src/main.rs');
  ok('negative control: a source file is still refused without the log lead', source.code === 2 && !source.out.includes(LEAD) && /code 'fn main' --dir src\/main\.rs/.test(source.out), source.out.trim());
  const headSource = verdict('head -n 20 src/main.rs');
  ok('negative control: a head of a source file leads with Read, not the test-log pattern', headSource.code === 2 && !headSource.out.includes(LEAD) && !headSource.out.includes('FAIL|panicked'), headSource.out.trim());
} finally {
  cleanup();
  done();
}

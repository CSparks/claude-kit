// q lines drop-in (KIT-T1875): an excerpt read of one file refused in a shell command names, beside the Read tool, the
// `q lines --range` form of the same lines, so a chained command keeps its shape; the replacement table on every agent's
// first screen carries the same form; the printed form itself passes the gate.
// Run: node hooks/q-lines-dropin.test.mjs

import { adopted, cleanup, hook, reporter } from './test-harness.mjs';
import { REPLACEMENT_TABLE, linesRange, useRead } from './lib/agent-gate-guide.mjs';

const { ok, done } = reporter('q-lines-dropin');
const BLOCK = 2;
const PASS = 0;

try {
  const RANGES = [["sed -n '20,70p' a.rs", '20-70'], ["sed -n '12p' a.rs", '12'], ["awk 'NR>=10 && NR<=20' a.rs", '10-20'], ['head -n 40 a.rs', '1-40'], ['head -30 a.rs', '1-30'], ['tail -n 25 a.log', '-25'], ['cat a.rs', 'A-B']];
  for (const [command, range] of RANGES) ok(`${command} -> --range ${range}`, linesRange(command) === range, linesRange(command));
  ok('the USE line names the Read tool and the q lines form of the same lines', /Read tool: file_path "src\/a\.rs", offset 20, limit 51; inside a shell command: q lines "src\/a\.rs" --range 20-70/.test(useRead('src/a.rs', ["sed -n '20,70p' src/a.rs"], false)));
  ok('a saved log gets the q lines form too', /q lines "target\/run\.log" --range -30/.test(useRead('target/run.log', ['tail -30 target/run.log'], true)));
  ok('the replacement table on every agent\'s first screen carries the shell form', REPLACEMENT_TABLE.some((l) => /An excerpt of ONE named file.*`q lines <file> --range A-B`/.test(l)));

  const repo = adopted(false);
  const gate = (command) => hook('query-gate.mjs', { tool_name: 'Bash', tool_input: { command } }, repo);
  const refused = gate("sed -n '1,200p' hooks/lib/gate-tokens.mjs");
  ok('the live refusal of a line-range read names the q lines drop-in', refused.code === BLOCK && refused.out.includes('q lines "') && refused.out.includes('--range 1-200'), refused.out.slice(0, 500));
  ok('the head form is refused with its range', /--range 1-30/.test(gate('head -30 hooks/lib/riders.mjs').out));
  ok('the printed q lines form passes the gate', gate('q lines hooks/lib/gate-tokens.mjs --range 1-200').code === PASS);
} finally {
  cleanup();
}
done();

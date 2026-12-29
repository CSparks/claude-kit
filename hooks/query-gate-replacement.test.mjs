// KIT-T1720: every retrieval-gate refusal prints, directly under the refused command, one `USE:` line holding the exact call
// that does the same job: a pattern in one named file -> q code --dir on it; an excerpt of one named file -> the Read tool
// with the offset and limit the command asked for; a saved run output under target/ -> builds --result or Read; a tree-wide
// search -> q code; a work-store item -> q show. The four-line table the agent definitions open with is the same text.
// Run: node hooks/query-gate-replacement.test.mjs

import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { adopted, cleanup, hook, reporter } from './test-harness.mjs';
import { REPLACEMENT_TABLE, replacementTableText } from './lib/agent-gate-guide.mjs';
import { standingRulesText } from './lib/rule-block.mjs';

const { ok, done } = reporter('query-gate-replacement');
const ROOT = fileURLToPath(new URL('..', import.meta.url));
const FILE = 'crates/x/src/lib.rs';
const BLOCK = 2;

try {
  const repo = adopted(false);
  const refusal = (command, tool = 'Bash', input = { command }) => hook('query-gate.mjs', { tool_name: tool, tool_input: input }, repo);
  const useLine = (out) => out.split('\n').find((l) => l.startsWith('USE:')) || '';
  const underCommand = (out) => out.split('\n').slice(0, 6).some((l) => l.startsWith('USE:'));

  const intents = [
    ['pattern in one file (grep)', `grep -n usePhysics ${FILE}`, [/code usePhysics\b.*--dir crates\/x\/src\/lib\.rs/]],
    ['pattern in one file (rg, quoted)', `rg -n "fn main" ${FILE}`, [/code 'fn main'.*--dir crates\/x\/src\/lib\.rs/]],
    ['pattern in one file (sed address)', `sed -n '/usePhysics/p' ${FILE}`, [/code usePhysics\b.*--dir crates\/x\/src\/lib\.rs/]],
    ['excerpt: sed range', `sed -n 20,70p ${FILE}`, [/Read tool: file_path "crates\/x\/src\/lib\.rs", offset 20, limit 51/]],
    ['excerpt: sed one line', `sed -n '12p' ${FILE}`, [/Read tool: file_path "crates\/x\/src\/lib\.rs", offset 12, limit 1\b/]],
    ['excerpt: head', 'head -n 40 docs/guide.md', [/Read tool: file_path "docs\/guide\.md", offset 1, limit 40\b/]],
    ['excerpt: tail', `tail -n 30 ${FILE}`, [/Read tool: file_path "crates\/x\/src\/lib\.rs", offset = its line count \(wc -l crates\/x\/src\/lib\.rs\) minus 30/]],
    ['excerpt: awk line range', `awk 'NR>=10 && NR<=20 {print NR": "$0}' ${FILE}`, [/Read tool: file_path "crates\/x\/src\/lib\.rs", offset 10, limit 11\b/]],
    ['excerpt: cat into head', `cat ${FILE} | head -40`, [/Read tool: file_path "crates\/x\/src\/lib\.rs", offset 1, limit 40\b/]],
    ['saved run output: tail of a test log', 'tail -5 target/out.txt', [/the Read tool on that log, file_path "target\/out\.txt", offset = its line count \(wc -l target\/out\.txt\) minus 5/, /builds --result <run id>/]],
    ['saved run output: grep of a build log', 'grep -c ERROR target/build.log', [/code ERROR\b.*--dir target\/build\.log/, /builds --result <run id>/]],
    ['the broker finished log', 'tail -5 target/broker/finished.log', [/^USE: builds --result <run id>/]],
    ['tree-wide: recursive grep', 'grep -rn usePhysics src/', [/code usePhysics/]],
    ['tree-wide: rg of the tree', 'rg usePhysics', [/code usePhysics/]],
    ['work store: pattern in one item', 'grep uat .ai/tickets/KIT-T001.md', [/q\.mjs" show KIT-T001/, /Grep tool on that copy/]],
    ['work store: item piped into grep', 'cat .ai/tickets/KIT-T001.md | grep uat', [/q\.mjs" show KIT-T001/]],
    ['work store: directory search', 'grep -rn physics .ai/decisions/', [/q\.mjs" fts physics/]],
  ];
  for (const [name, command, expected] of intents) {
    const r = refusal(command);
    const use = useLine(r.out);
    ok(`${name}: refused`, r.code === BLOCK, r.out.trim());
    ok(`${name}: a USE line sits under the refused command`, underCommand(r.out), r.out.trim());
    for (const re of expected) ok(`${name}: the USE line matches ${re}`, re.test(use), use || r.out.trim());
  }

  const log = refusal('tail -5 target/broker/finished.log');
  ok('the finished log refusal names the command that lists the ended runs', log.out.includes('builds --ended [N]'), log.out.trim());

  const tool = refusal('', 'Grep', { pattern: 'usePhysics', path: 'crates' });
  ok('the Grep tool over a directory: the USE line is q code with its pattern', tool.code === BLOCK && /code usePhysics/.test(useLine(tool.out)), tool.out.trim());

  ok('the table is four lines', REPLACEMENT_TABLE.length === 4);
  ok('the table names each tool and sends a one-file search to q code --dir, never the Grep tool', ['--dir <file>', 'Read tool', 'builds --result', 'q code', 'q show'].every((t) => REPLACEMENT_TABLE.join('\n').includes(t)));
  const agents = readdirSync(join(ROOT, 'agents')).filter((f) => f.endsWith('.md') && f !== 'README.md');
  const bodyOf = (text) => text.replace(/^---\n[\s\S]*?\n---\n\s*/, '');
  const head = `${replacementTableText()}\n\n${standingRulesText()}\n`;
  for (const a of agents) ok(`agents/${a}: the replacement table opens the body, then the standing rules`, bodyOf(readFileSync(join(ROOT, 'agents', a), 'utf8')).startsWith(head));
} finally {
  cleanup();
}
done();

// Automated test for the retrieval gate (hooks/query-gate.mjs). Spins up throwaway
// adopted repos and asserts: BLOCK on store search + tree-wide source discovery;
// ALLOW on piped output filtering, q/code-graph calls, non-search commands, and unadopted repos
// (single-file search: query-gate-one-file.test.mjs). Run: node hooks/query-gate.test.mjs

import { spawnSync, execFileSync } from 'node:child_process';
import '../lib/under-test.mjs';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { hiddenBehindQuotes } from '../hidden-command-cases.mjs';

const HOOK = fileURLToPath(new URL('./query-gate.mjs', import.meta.url));
let failures = 0;

function makeRepo({ adopt = true } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'qg-'));
  execFileSync('git', ['init', '-q'], { cwd: dir });
  if (adopt) mkdirSync(join(dir, '.ai', 'decisions'), { recursive: true });
  return dir;
}

function run(dir, command, tool_name) {
  const r = spawnSync(process.execPath, [HOOK], {
    cwd: dir, input: JSON.stringify({ tool_name, tool_input: { command } }), encoding: 'utf8',
  });
  return { code: r.status, err: r.stderr || '' };
}

function expect(name, actual, wanted) {
  const ok = actual === wanted;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}  (exit=${actual}, want=${wanted})`);
  if (!ok) failures++;
}

const d = makeRepo();
const un = makeRepo({ adopt: false });

// BLOCK — DISCOVERY search over the .ai work store (recursive/dir → q owns it).
expect('blocks grep over .ai store', run(d, 'grep -rn "physics" .ai/decisions/').code, 2);
expect('blocks find over the store', run(d, 'find .ai/tickets -name "*.md"').code, 2);

// BLOCK — tree-wide source discovery (JS/TS — code-graph CAN answer these).
expect('blocks recursive grep of source', run(d, 'grep -rn "PhysicsSim" src/').code, 2);
expect('blocks bare rg (recursive by default)', run(d, 'rg PhysicsSim').code, 2);
{
  const alt = run(d, 'grep -rn "rayon\\|ComputeTaskPool" engine/src engine/Cargo.toml').err;
  expect('KIT-T1307: the block of an alternation grep over named paths gives the q code line with --regex and each --path', /code 'rayon\\\|ComputeTaskPool' --regex --path engine\/src --path engine\/Cargo\.toml\n/.test(alt), true);
  const store = run(d, 'grep -rn "chunk\\|plant" .ai/tickets').err;
  expect('KIT-T1311: the block of an alternation grep of the .ai store gives q fts with each term and --any, and names q show', /q\.mjs" fts chunk plant --any\n/.test(store) && /q\.mjs" show <id>/.test(store), true);
  expect('KIT-T1311 control: a single-term store grep gives plain q fts', /q\.mjs" fts physics\n/.test(run(d, 'grep -rn "physics" .ai/tickets').err), true);
  mkdirSync(join(d, '.ai', 'tickets'), { recursive: true });
  const first = (command) => run(d, command).err;
  expect('KIT-T1314: a recursive grep with --include over the bare .ai directory blocks and names q fts', /q\.mjs" fts Handoff\n/.test(first('grep -rn --include="*.md" "Handoff" .ai')) && /q\.mjs" show <id>/.test(first('grep -rn --include="*.md" "Handoff" .ai')), true);
  expect('KIT-T1314: a grep with a --glob over the store and no path operand blocks', run(d, "rg --glob '.ai/tickets/*.md' Handoff").code, 2);
  expect('KIT-T1314: a grep after a cd into .ai/tickets of one named item blocks and names q show', /q\.mjs" show RDG-T094\n/.test(first('cd .ai/tickets && grep -n Handoff RDG-T094-x.md')), true);
  expect('KIT-T1314: a recursive grep after a cd into .ai blocks and names q fts', /q\.mjs" fts Handoff\n/.test(first('cd .ai && grep -rn Handoff tickets')), true);
  expect('KIT-T1314 control: a plain read of one item after a cd into the store passes', run(d, 'cd .ai/tickets && sed -n 1,40p RDG-T094-x.md').code, 0);
  const oneFile = (command) => /one-file-search|pattern search of a named file/.test(run(d, command).err) && !/work store/.test(run(d, command).err);
  expect('KIT-T1342: a cd outside the store then a grep of a named file is a one-file search, not a store read', oneFile('cd src && grep -n Handoff main.ts'), true);
  expect('KIT-T1342: a file named like the store extension (notes.ai) is a one-file search, not a store read', oneFile('grep -n Handoff notes.ai'), true);
  expect('KIT-T1342: q show to a file in the repo then a grep of that file is a one-file search', oneFile('q show RDG-T094 > t.txt; grep -n Handoff t.txt'), true);
  expect('KIT-T1307 control: a grep with no path operand keeps the add --path hint', /code PhysicsSim\s+\(add --lang L --path P as needed\)/.test(run(d, 'grep -rn PhysicsSim').err), true);
}
expect('KIT-T705 negative control: node -e with escaped quotes and no search word passes', run(d, 'node -e "console.log(\\"x\\")"').code, 0);
expect('KIT-T705: blocks a recursive grep hidden behind an escaped quote', run(d, hiddenBehindQuotes('grep -rn "PhysicsSim" src/')[0]).code, 2);
expect("KIT-T705: blocks a recursive grep hidden behind a $'…' string", run(d, hiddenBehindQuotes('grep -rn "PhysicsSim" src/')[1]).code, 2);
expect("KIT-T784: a git commit heredoc whose body holds an apostrophe and grep -r passes", run(d, "git commit -q -F - <<'EOF'\nfix: ancestors' grep -rn x src/ .ai/tickets\nEOF").code, 0);
expect("KIT-T784 control: a shell heredoc body is still judged", run(d, "bash <<'EOF'\ngrep -rn \"PhysicsSim\" src/\nEOF").code, 2);
expect("KIT-T784 control: a grep after a heredoc commit is still blocked", run(d, "git commit -q -F - <<'EOF'\nmsg\nEOF\ngrep -rn \"PhysicsSim\" src/").code, 2);
expect('KIT-T784: a node -e file edit with escaped quotes and "grep" inside its string passes', run(d, "node -e 'const s=fs.readFileSync(p,\"utf8\").replace(/\\x27/g,\"\\\\\"\").replace(\"use grep -r\",\"use q\")'").code, 0);
expect('KIT-T784: a t comment whose text holds escaped quotes and grep passes', run(d, 't comment KIT-T1 "saw \\"grep -r src\\" blocked"').code, 0);
expect('KIT-T784 control: a leading sed hidden behind escaped quotes is still blocked', run(d, 'echo \\" ; sed -n 1p .ai/tickets/a.md .ai/tickets/b.md ; echo \\"').code, 2);
expect('blocks git grep discovery', run(d, 'git grep usePhysics').code, 2);
expect('blocks rg with --include=*.ts (indexed ext)', run(d, 'rg --include=*.ts "useState" src/').code, 2);

// KIT-T1100: the target decides store or source, never a store word inside the pattern.
expect('KIT-T1100: a store word in the pattern of a one-file source grep is a one-file search, never store-grep', /pattern search of a named file/.test(run(d, 'grep -n "notes/ or .ai/ paths" crates/x/src/fly_probe.rs').err), true);
const sourceTree = run(d, 'grep -rn "notes/" src/');
expect('KIT-T1100: a recursive source grep with a store word is source discovery, not store-grep', sourceTree.code === 2 && !sourceTree.err.includes('searching the .ai work store') && sourceTree.err.includes('source-discovery'), true);
expect('KIT-T1100: that source redirect names q code with the pattern', sourceTree.err.includes('code') && sourceTree.err.includes('notes/'), true);
const storeTarget = run(d, 'grep -rn "fly_probe" .ai/tickets/');
expect('KIT-T1100: a store target is still store-grep and names q fts', storeTarget.code === 2 && storeTarget.err.includes('searching the .ai work store') && storeTarget.err.includes('fts'), true);
expect('KIT-T1100: a PowerShell Select-String over a store path is still store-grep', run(d, 'Select-String -Path .ai\\tickets\\* -Pattern x').err.includes('searching the .ai work store'), true);

// KIT-T1106: a bash `\"` inside a double-quoted filter pattern is a literal quote, not an ambiguity.
const escapedFilter = 'cargo test -p dirt-empire 2>&1 | grep -E "test result|\\"Ambiguous shell quoting\\"|FAILED" | tail -20';
expect('KIT-T1106: a cargo test pipeline whose grep filter holds an escaped double quote passes in Bash', run(d, escapedFilter, 'Bash').code, 0);
expect('KIT-T1106: the same pipeline passes with no tool name (bash is the default shell)', run(d, escapedFilter).code, 0);
expect('KIT-T1106 control: a recursive source grep with escaped quotes is still source discovery', run(d, 'grep -rn \\"PhysicsSim\\" src/', 'Bash').err.includes('grepping the source tree to discover code'), true);
expect('KIT-T1106 control: a store grep with escaped quotes is still store-grep', run(d, 'grep -rn \\"physics\\" .ai/decisions/', 'Bash').err.includes('searching the .ai work store'), true);
const psFilter = run(d, escapedFilter, 'PowerShell');
expect('KIT-T1106 control: PowerShell escape rules keep the line ambiguous and the block names the span', psFilter.code === 2 && psFilter.err.includes('Ambiguous span: an escape character before a quote'), true);
const singleQuoted = 'cargo test -p dirt-empire 2>&1 | grep -E \'test result|"Ambiguous shell quoting"|FAILED\' | tail -20';
expect('KIT-T1106: the single-quoted rewrite the block names passes in Bash and PowerShell', run(d, singleQuoted, 'Bash').code === 0 && run(d, singleQuoted, 'PowerShell').code === 0, true);
expect('KIT-T1106: the PowerShell block names the single-quote rewrite', psFilter.err.includes('single-quoted pattern is never ambiguous'), true);
expect("KIT-T1106 control: a $'…' string around a search is still ambiguous", run(d, "echo $'a\\'' ; grep -rn x src/ ; echo $'\\''", 'Bash').code, 2);

// KIT-T272 COVERAGE MODEL — a redirect fires only when the target can answer. `find … -name` is a
// FILENAME lookup, outside code-graph's coverage (it has no filename query, and indexes no assets) —
// so it passes; Glob is the tool for it. Reading ONE named store file is the maintainer's allowed case.
expect('allows find -name *.ts (filename lookup is Glob, not code-graph)', run(d, 'find . -name "*.ts"').code, 0);
expect('allows find over an ASSET dir (the lived FP: dead-ended to code-graph)', run(d, "find assets/meshes -name '*raider*'").code, 0);
expect('allows cat of ONE named decision ITEM file (q has no raw shape/next-id)', run(d, 'cat .ai/decisions/HOD-D004.md').code, 0);
expect('allows sed-paginate of ONE named ticket ITEM file', run(d, 'sed -n 1,5p .ai/tickets/KIT-T001.md').code, 0);
// KIT-T871 / KIT-D134: a pattern search of an ITEM file is q's (q show / q fts), a glob is never one file,
// and a plain read of one named file stays the Read-tool case. Config/state single-file greps still pass.
expect('KIT-T871: blocks a single-file grep of a store item file (q show answers it)', run(d, 'grep uat .ai/tickets/KIT-T001.md').code, 2);
expect('KIT-T919: blocks grep -n -i -A25 over a ticket glob', run(d, 'grep -n -i -A25 "Handoff" .ai/tickets/GG-T190*.md').code, 2);
expect('KIT-T919: blocks grep -c over a ticket glob', run(d, 'grep -c "Handoff B2-lane-reuse" .ai/tickets/GG-T190*.md').code, 2);
expect('KIT-T919: blocks sed -n over an inbox glob', run(d, 'sed -n 1,40p .ai/inbox/*2026-11-09-2142*').code, 2);
expect('KIT-T871: blocks sed -n over a glob that ends in .md', run(d, 'sed -n 1,40p .ai/tickets/GG-T190*.md').code, 2);
expect('KIT-T871: blocks a sed pattern search of one named item file', run(d, "sed -n '/Handoff/p' .ai/tickets/KIT-T001.md").code, 2);
expect('KIT-T871: blocks an awk search of one named item file', run(d, "awk '/uat/' .ai/decisions/KIT-D001.md").code, 2);
expect('KIT-T871: blocks cat of an item file piped into grep', run(d, 'cat .ai/tickets/KIT-T001.md | grep uat').code, 2);
expect('KIT-T871: blocks sed -n range piped into grep', run(d, 'sed -n 1,40p .ai/tickets/KIT-T001.md | grep uat').code, 2);
expect('KIT-T871: blocks Select-String over an item file', run(d, 'Select-String -Path .ai/tickets/KIT-T001.md -Pattern uat').code, 2);
// KIT-T980: a q read piped through filters is not an item-file read, whatever the sed script's slashes spell.
expect('KIT-T980: q show piped through a quoted sed range and grep passes', run(d, "q show KIT-T001 | sed -n '/Notes/,/History/p' | grep -n uat").code, 0);
expect('KIT-T980: q show piped through an unquoted sed range and grep passes', run(d, 'q show KIT-T001 | sed -n /Notes/,/History/p | grep uat').code, 0);
expect('KIT-T980: node q.mjs show piped through sed -n and grep -i passes', run(d, 'node scripts/q.mjs show KIT-T001 | sed -n 1,40p | grep -i uat').code, 0);
expect('KIT-T980 control: sed -e script naming an item file piped into grep still blocks', run(d, "sed -e '/Notes/p' .ai/tickets/KIT-T001.md | grep uat").code, 2);
expect('KIT-T980 control: a piped grep that names a store file still blocks', run(d, "q show KIT-T001 | grep uat .ai/tickets/KIT-T001.md").code, 2);
expect('KIT-T871 negative control: a plain cat of ONE named item file passes (Read-tool case)', run(d, 'cat .ai/tickets/KIT-T001.md').code, 0);
expect('KIT-T871 negative control: a sed line-range read of ONE named item file passes', run(d, 'sed -n 1,40p .ai/tickets/KIT-T001.md').code, 0);
expect('KIT-T871 negative control: a filter over git output naming "tickets" passes', run(d, 'git log | grep tickets').code, 0);
expect('KIT-T871 negative control: a grep of a non-store notes dir file is a one-file search, not a store read', /pattern search of a named file/.test(run(d, 'grep todo src/notes/api.md').err), true);
{
  const idBlock = run(d, 'grep -c "Handoff" .ai/tickets/GG-T190*.md').err;
  expect('KIT-T871: the block names q show for the item id', /q\.mjs" show GG-T190\b/.test(idBlock), true);
  expect('KIT-T871: the block points a single file at the Read tool', /Read tool/.test(idBlock), true);
  expect('KIT-T871: an inbox block names q inbox', /Exact equivalent:\s+node "[^"]+q\.mjs" inbox/.test(run(d, 'sed -n 1,40p .ai/inbox/*2026-11-09-2142*').err), true);
}
expect('allows a heredoc/redirect WRITE whose body names a store path (memory-file FP)',
  run(d, "cat >> memory.md <<'EOF'\nsee .ai/decisions/HOD-D004.md\nEOF").code, 0);
expect('allows the ls+cat store-format lookup (the 4th over-block)',
  run(d, 'ls .ai/decisions | tail -5 && cat .ai/decisions/HOD-D004.md').code, 0);

// A pattern search of ONE file is q code --dir's (KIT-D134, KIT-T1342); a pipe only filters a command's OUTPUT.
expect('KIT-T1342: blocks a targeted grep of one file (q code --dir answers it)', run(d, 'grep usePhysics src/main.ts').code, 2);
expect('KIT-T1342: blocks rg on one specific file', run(d, 'rg usePhysics src/main.ts').code, 2);
expect('allows piped output filter', run(d, 'git log --oneline | grep physics').code, 0);
expect('allows q output piped to grep', run(d, 'node scripts/q.mjs sql "select 1" | grep x').code, 0);

// KIT-T056 — chain/pipe escapes are judged; legit user dirs named like stores pass.
expect('blocks ||-chained store grep (leader-split escape)', run(d, 'true || grep -rn x .ai/decisions/').code, 2);
// KIT-T056 intent (every segment is judged) with a DISCOVERY store op — a single named-file read
// is now allowed (KIT-T272), so these probe the recursive/dir form that still routes to q.
expect('blocks ;-chained store DISCOVERY after a pipe', run(d, 'git log | grep x; grep -rn secret .ai/decisions/').code, 2);
expect('blocks piped grep doing DISCOVERY over a store dir', run(d, 'echo x | grep -rn y .ai/tickets/').code, 2);
expect('blocks find|xargs grep discovery', run(d, 'git ls-files | xargs grep -r usePhysics src/').code, 2);
expect('KIT-T1342: a grep of src/notes/ (user dir, not the store) is judged as a one-file search', run(d, 'grep todo src/notes/api.md').code, 2);
expect('allows cat of src/tickets/ file (user dir)', run(d, 'cat src/tickets/parser.ts').code, 0);
expect('blocks centralized store path DISCOVERY (projects/<name>/tickets)', run(d, 'grep -rn x D:/data/projects/foo/tickets/').code, 2);
expect('still blocks bare store dir at token start', run(d, 'grep -rn x tickets/').code, 2);
expect('allows piped grep with pattern containing no path', run(d, 'git log --oneline | grep -i decisions').code, 0);
expect('allows piped filter whose quoted PATTERN has regex slashes', run(d, "npm test | select-string -pattern '^(all pass|\\d+ FAIL)'").code, 0);
expect('allows piped grep with unquoted slashed PATTERN (no file arg)', run(d, 'git log | grep src/notes').code, 0);

// KIT-T080 — a targeted read/grep of ONE CONFIG/STATE store file is allowed (q can't return it);
// individual ITEM files (tickets/decisions/...) still route to q; tree-wide/multi still blocks.
expect('allows cat of .ai/config.yml', run(d, 'cat .ai/config.yml').code, 0);
expect('allows sed paginate of config.yml', run(d, "sed -n '1,80p' .ai/config.yml").code, 0);
expect('allows head -n of SESSION.md (flag value not a path)', run(d, 'head -n 40 .ai/SESSION.md').code, 0);
expect('allows targeted grep of config.yml', run(d, 'grep uat .ai/config.yml').code, 0);
// KIT-T272: reading ONE named item file is now allowed (the maintainer's specific-named-file case;
// CLAUDE.md itself says "Read .ai/tickets/T-001*.md"). Multi-file / discovery over the store still routes to q.
expect('allows reading ONE named decision ITEM file (KIT-T272)', run(d, 'cat .ai/decisions/HOD-D004.md').code, 0);
expect('allows reading ONE named ticket ITEM file (KIT-T272)', run(d, 'sed -n 1,5p .ai/tickets/KIT-T001.md').code, 0);
expect('blocks multi-file store read (not "one specific")', run(d, 'cat .ai/config.yml .ai/SESSION.md').code, 2);

// KIT-T085 — a WGSL/Python grep the code index cannot answer exactly is allowed: code-graph
// resolves import edges for JS/TS and Rust only, so blocking other source discovery is a dead end.
expect('redirects grep --include=*.rs to the code index (KIT-T101)', run(d, 'grep -rn "set_environment" --include=*.rs src/').code, 2);
expect('redirects grep --include=*.wgsl to the code index (KIT-T101)', run(d, 'grep -rn "terrain" --include=*.wgsl src/shaders/').code, 2);
expect('the redirect names the exact q equivalent', /q\.mjs" code terrain --lang wgsl --path src\/shaders/.test(run(d, 'grep -rn "terrain" --include=*.wgsl src/shaders/').err), true);
expect('redirects rg -t rust to the code index (KIT-T101)', run(d, 'rg -t rust "fn spawn"').code, 2);
{
  const rustInverse = run(d, 'rg -v -t rust "fn spawn"');
  expect('KIT-T1630: a Rust grep the index cannot answer exactly gets the code-graph redirect (-v)', rustInverse.code === 2 && /--query importers-of/.test(rustInverse.err), true);
  expect('KIT-T1630: the same grep with --include=*.rs is judged alike', run(d, 'rg -v --include=*.rs "fn spawn"').code, 2);
  expect('still allows a Python grep the index cannot answer exactly (-v)', run(d, 'rg -v -t py "def spawn"').code, 0);
}
expect('allows find . -name "*.rs" (Rust — not indexed)', run(d, 'find . -name "*.rs"').code, 0);
expect('allows find . -name "*.wgsl" (WGSL — not indexed)', run(d, 'find . -name "*.wgsl"').code, 0);
expect('redirects rg --include=*.rs to the code index (KIT-T101)', run(d, 'rg --include=*.rs "impl Vehicle"').code, 2);
expect('still blocks rg --include=*.ts (TS is indexed)', run(d, 'rg --include=*.ts "PhysicsSim"').code, 2);
expect('still blocks plain rg with no ext signal (unknown scope)', run(d, 'rg PhysicsBody').code, 2);

// KIT-T424 — the code-graph redirect states the languages code-graph actually indexes, read
// from its family table, and never claims it is JS/TS-only.
{
  const { FAMILIES } = await import('../../scripts/code-graph-families.mjs');
  const graphBlock = run(d, 'rg -v --include=*.ts "PhysicsSim"');
  expect('a TS grep the index cannot answer gets the code-graph redirect', graphBlock.code, 2);
  expect('the redirect names every code-graph family, rust included', FAMILIES.every((f) => graphBlock.err.includes(f.name)) && /definitions[^\n]*rust/.test(graphBlock.err), true);
  expect('the redirect no longer claims code-graph is JS/TS-only', /only indexes JS\/TS/.test(graphBlock.err), false);
}

// KIT-T167 — listing workflow DATA (.ai stores, the claude-kit-data projects tree) is not
// source discovery: code-graph indexes none of it. store-grep stays the arbiter for .ai paths;
// the data root, which no store pattern matches, is simply allowed.
expect('allows listing a claude-kit-data project dir (was a source-discovery false positive)',
  run(d, 'Get-ChildItem -Recurse D:\\dev\\claude-kit-data\\projects\\gridiron-blitz').code, 0);
expect('allows a recursive listing of claude-kit-data (forward slashes)',
  run(d, 'find D:/dev/claude-kit-data/projects -name "*.md"').code, 0);
expect('a .ai listing blocks under store-grep, NOT source-discovery',
  run(d, 'Get-ChildItem -Recurse .ai/tickets').err.includes('searching the .ai work store'), true);
expect('a .ai listing is still blocked (q is the route)', run(d, 'Get-ChildItem -Recurse .ai/tickets').code, 2);
// Negative control: the workflow-data exemption must not leak into real source discovery.
expect('STILL blocks recursive source grep (exemption did not widen)', run(d, 'rg foo src/').code, 2);
// KIT-T272: `find src -name` now passes — filename lookup is outside code-graph's coverage. The
// SEARCH block (the hook's real point) is what must stay: a symbol grep over source still blocks.
expect('allows find over src (filename lookup, not code-graph coverage — KIT-T272)', run(d, 'find src -name "*.ts"').code, 0);
expect('STILL blocks a symbol SEARCH over source (the block that earns its keep)', run(d, 'grep -rn useState src/').code, 2);

// KIT-T236 — a query-tool failure is a stop-and-file, stated on both block messages.
expect('store-grep message states the hard-stop-and-file rule',
  run(d, 'grep -rn "physics" .ai/decisions/').err.includes('HARD STOP'), true);
expect('source-discovery message states the hard-stop-and-file rule',
  run(d, 'rg PhysicsSim').err.includes('HARD STOP'), true);
// KIT-T238 — the store-grep message names the inbox verbs it forces traffic onto.
expect('store-grep message lists q inbox / q confirmations',
  /q\.mjs" inbox[\s\S]*q\.mjs" confirmations/.test(run(d, 'grep -rn x .ai/inbox/').err), true);

// KIT-T085 AC3 — targeted grep of .ai/config.yml is allowed (KIT-T080 carve-out).
expect('allows grep of ids from config.yml (AC3)', run(d, 'grep ids .ai/config.yml').code, 0);
expect('allows grep of key from config.yml', run(d, 'grep key .ai/config.yml').code, 0);

// ALLOW — the query tools themselves, ordinary commands, and unadopted repos.
expect('allows q governing', run(d, 'node scripts/q.mjs governing src/main.ts').code, 0);
expect('allows code-graph query', run(d, 'node scripts/code-graph.mjs --query defines PhysicsSim').code, 0);
expect('allows a build command', run(d, 'npm run build').code, 0);
expect('no-ops on unadopted repo', run(un, 'grep -rn secret .ai/').code, 0);

// KIT-T280 — a newline separates commands: a piped tail/head filter on one line must not be
// judged together with the next line's .ai path (git add, mv, mkdir are not content searches).
expect('allows tail filter, newline, git add of a store path', run(d, 'node t.mjs status X review | tail -1\ngit add .ai/tickets/KIT-T1*').code, 0);
expect('allows 2>&1 | tail then mv into .ai', run(d, 'node cap.mjs x 2>&1 | tail -1; mv .ai/inbox/a.md .ai/inbox/triaged/').code, 0);
expect('still blocks a real store grep after a newline', run(d, 'echo hi\ngrep -rn physics .ai/decisions/').code, 2);

// KIT-T392 — a grep of dependency sources (cargo registry / vendor dir) is redirected to the exact
// `q code <text> --registry <crate-version>` command; one named file inside stays a plain grep.
const regCrate = '~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/rapier3d-0.25.1';
const regGrep = run(d, `rg -t rust "reset_forces" ${regCrate}`);
expect('blocks rg over a registry crate dir (the dir name looks like a file)', regGrep.code, 2);
expect('registry redirect names the exact --registry equivalent', /code reset_forces --registry rapier3d-0\.25\.1/.test(regGrep.err) ? 1 : 0, 1);
expect('blocks grep -r over a glob-indexed registry crate src dir', run(d, 'grep -rn "wake" ~/.cargo/registry/src/*/avian3d-0.7.0/src').code, 2);
const vendorGrep = run(d, 'rg "extrude" rapid-game/rust/vendor/manifold-rs');
expect('blocks rg over a vendored crate', vendorGrep.code, 2);
expect('vendor redirect names the vendored crate', /code extrude --registry manifold-rs/.test(vendorGrep.err) ? 1 : 0, 1);
expect('a registry search naming no crate asks for one', /--registry <crate-version>/.test(run(d, 'rg foo ~/.cargo/registry/src').err) ? 1 : 0, 1);
expect('KIT-T1342: blocks grep of ONE file inside a registry crate and names --registry', (() => { const r = run(d, `grep -n reset_forces ${regCrate}/src/lib.rs`); return r.code === 2 && /code reset_forces --registry rapier3d-0\.25\.1/.test(r.err); })(), true);
expect('allows a piped filter that merely names a vendor word', run(d, 'cargo tree | grep vendor').code, 0);

// FAIL-OPEN (KIT-T272) — this hook is loaded LIVE by other sessions; a crash/parse error mid-flight
// must NEVER block a tool call. Feed raw non-JSON on stdin and assert exit 0, not a block.
function runRaw(dir, input) {
  const r = spawnSync(process.execPath, [HOOK], { cwd: dir, input, encoding: 'utf8' });
  return r.status;
}
expect('fail-open: malformed (non-JSON) payload exits 0, never blocks', runRaw(d, 'not json {{{'), 0);
expect('fail-open: empty payload exits 0', runRaw(d, ''), 0);
expect('fail-open: JSON without tool_input exits 0', runRaw(d, JSON.stringify({ foo: 1 })), 0);

// KIT-T464 — a scratchpad/temp path is output, not source: bash and PowerShell agree.
const SP = String.raw`C:\Users\me\AppData\Local\Temp\claude\scratchpad`;
expect('allows grep of a scratchpad log', run(d, `grep -n foo ${SP}\\run.log`).code, 0);
expect('allows Select-String of a scratchpad log', run(d, `Select-String -Path ${SP}\\run.log -Pattern foo`).code, 0);
expect('allows Select-String of a QUOTED scratchpad log', run(d, `Select-String -Path "${SP}\\run.log" -Pattern "foo"`).code, 0);
expect('allows grep -r over the scratchpad dir', run(d, `grep -rn foo ${SP}`).code, 0);
expect('allows Select-String over the scratchpad dir', run(d, `Select-String -Path ${SP}\\* -Pattern foo`).code, 0);
expect('still blocks recursive grep of source', run(d, 'grep -rn foo src/').code, 2);
// A single named file, even through a variable, is not discovery (the scratchpad-log false positive).
expect('allows Select-String -Path $l (one named log through a variable)', run(d, 'Select-String -Path $l -Pattern "foo"').code, 0);
expect('allows sls of a variable path with an alternation pattern', run(d, "sls -Path $log -Pattern 'ERROR|FAIL'").code, 0);
expect('negative control: Select-String over a source wildcard still blocks', run(d, 'Select-String -Path src\* -Pattern foo').code, 2);
expect('negative control: grep -rn over the source tree still blocks', run(d, 'grep -rn "PhysicsSim" src/').code, 2);
expect('still blocks Select-String -Recurse of source', run(d, 'Select-String -Path src\\* -Pattern foo -Recurse').code, 2);

// The Grep tool is `rg`: the gate judges it with the same rules, so it is no way around a block.
function runGrepTool(dir, tool_input) {
  const r = spawnSync(process.execPath, [HOOK], { cwd: dir, input: JSON.stringify({ tool_name: 'Grep', tool_input }), encoding: 'utf8' });
  return { code: r.status, err: r.stderr || '' };
}
expect('Grep tool: blocks a tree-wide search with no path', runGrepTool(d, { pattern: 'PhysicsSim' }).code, 2);
expect('Grep tool: blocks a directory search', runGrepTool(d, { pattern: 'PhysicsSim', path: 'src' }).code, 2);
expect('Grep tool: blocks a store directory search', runGrepTool(d, { pattern: 'physics', path: '.ai/decisions' }).code, 2);
expect('Grep tool: the block names the q equivalent', /Exact equivalent|q\.mjs/.test(runGrepTool(d, { pattern: 'PhysicsSim' }).err), true);
// KIT-T1317: the Grep tool's own block says it was the Grep tool that was judged, and never advises the Grep tool as the way out.
const grepBlock = runGrepTool(d, { pattern: 'PhysicsSim', path: 'src' }).err;
expect('Grep tool: the block says the Grep tool is judged as the rg line and a directory search is q code', /You called the Grep tool/.test(grepBlock) && /ONE file passes/.test(grepBlock), true);
expect('Grep tool: the block never advises the Grep tool as the way out', /use the Grep\/Glob\/Read tools/.test(grepBlock), false);
const bashBlock = run(d, 'grep -rn "PhysicsSim" src/').err;
expect('control: a Bash grep block keeps the targeted-look advice and carries no Grep-tool note', /Grep|Read tool/.test(bashBlock) && !/You called the Grep tool/.test(bashBlock), true);
expect('Grep tool: allows one named file',runGrepTool(d, { pattern: 'foo', path: 'src/main.ts' }).code, 0);
expect('Grep tool: allows one named store file', runGrepTool(d, { pattern: 'foo', path: '.ai/SESSION.md' }).code, 0);
expect('Grep tool: allows a scratchpad directory', runGrepTool(d, { pattern: 'foo', path: SP }).code, 0);
expect('Grep tool: allows an unadopted repo', runGrepTool(un, { pattern: 'PhysicsSim' }).code, 0);

// KIT-T1650: a Grep tool search of a gitignored log directory leads with q code --dir on that directory, not a repo-wide q code.
writeFileSync(join(d, '.gitignore'), 'target/\n');
mkdirSync(join(d, 'target', 'logs'), { recursive: true });
const logDir = runGrepTool(d, { pattern: 'FAIL|passed', path: 'target/logs' });
expect('KIT-T1650: a gitignored log directory is blocked with q code --dir on it', logDir.code === 2 && /Exact equivalent:  node "[^"]+" code 'FAIL\|passed' --regex --dir target\/logs /.test(logDir.err), true);
expect('KIT-T1650 control: a source directory keeps the repo-scoped q code', /--dir/.test(runGrepTool(d, { pattern: 'PhysicsSim', path: 'src' }).err.split('Query the code graph')[0]), false);

console.log(failures ? `\n${failures} FAIL` : '\nall pass');
process.exit(failures ? 1 : 0);

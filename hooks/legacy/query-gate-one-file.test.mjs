// KIT-T1342 (KIT-D134): a pattern search of ONE named file with a Bash text tool is q code --dir's, and reading a file is
// Read's. The retrieval gate blocks grep/rg/git grep/sed -n '/x/p'/an awk-family regex pattern (any awk over a saved log,
// KIT-T1617)/Select-String of one file (and cat f | grep f)
// with the exact q line; reads, output filters, scratch and outside-repo files, config/state store files, the Grep tool on
// ONE file and the Read tool pass. Run: node hooks/query-gate-one-file.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from '../test-harness.mjs';

const { ok, done } = reporter('query-gate-one-file');

try {
  const repo = adopted(false);
  const unadopted = tmpDir('qg1-unadopted-');
  const outside = tmpDir('qg1-outside-');
  const slashed = (p) => p.replace(/\\/g, '/');
  const outsideLog = slashed(join(outside, 'run.log'));
  const gate = (command, tool = 'Bash', cwd = repo) => hook('query-gate.mjs', { tool_name: tool, tool_input: { command } }, cwd);
  const BLOCK = 2;
  const PASS = 0;

  const verdicts = [
    ['grep -n of a Rust file', 'grep -n usePhysics crates/x/src/lib.rs', BLOCK],
    ['rg of a markdown file', 'rg usePhysics docs/guide.md', BLOCK],
    ['grep of a WGSL file (no index language scope needed)', 'grep -n vs_main assets/shaders/road.wgsl', BLOCK],
    ['grep of a TOML file', 'grep -n bevy Cargo.toml', BLOCK],
    ['grep of a log inside the repo', 'grep -c ERROR target/build.log', BLOCK],
    ['grep -v (a flag q has no form for)', 'grep -v usePhysics crates/x/src/lib.rs', BLOCK],
    ['grep -r of one named file', 'grep -rn usePhysics src/a.cpp', BLOCK],
    ['grep of several named files', 'grep -n usePhysics src/a.cpp src/b.h', BLOCK],
    ['git grep of one file', 'git grep -n usePhysics -- src/a.cpp', BLOCK],
    ['sed pattern print of one file', "sed -n '/usePhysics/p' src/a.cpp", BLOCK],
    ['awk address of one file', "awk '/usePhysics/' src/a.cpp", BLOCK],
    ['cat of one file into grep', 'cat crates/x/src/lib.rs | grep -n fn', BLOCK],
    ['sed range of one file into grep', 'sed -n 1,80p crates/x/src/lib.rs | grep -n fn', BLOCK],
    ['KIT-T1606: cat of one file into a sed address search (the fleet-desktop form)', "cat src-tauri/Cargo.toml | sed -n '/dependencies/,$p' ; git --version", BLOCK],
    ['KIT-T1606: cat of one file into an awk address search', "cat crates/x/src/lib.rs | awk '/usePhysics/'", BLOCK],
    ['KIT-T1606 control: command output into a sed address search', "cargo metadata | sed -n '/name/p'", PASS],
    ['KIT-T1606 control: cat of one file into a sed substitution', "cat crates/x/src/lib.rs | sed 's/a/b/'", PASS],
    ['grep behind a prefix assignment', 'FOO=1 grep -n fn crates/x/src/lib.rs', BLOCK],
    ['grep after a chain', 'cd crates && grep -n fn x/src/lib.rs', BLOCK],
    ['KIT-T1551: sed -n range read of one file (Read has offset and limit)', 'sed -n 1,40p crates/x/src/lib.rs', BLOCK],
    ['KIT-T1551: sed -n of one line', "sed -n '12p' crates/x/src/lib.rs", BLOCK],
    ['KIT-T1551: head of one file', 'head -n 40 docs/guide.md', BLOCK],
    ['KIT-T1551: tail of one file', 'tail -n 20 crates/x/src/lib.rs', BLOCK],
    ['KIT-T1551: tail of a saved test log after a chain', 'cargo test -p x > target/out.txt 2>&1 ; tail -n 30 target/out.txt', BLOCK],
    ['KIT-T1551: tail with a bare count', 'tail -5 target/out.txt', BLOCK],
    ['KIT-T1551 control: tail -f follows a running log', 'tail -f target/out.txt', PASS],
    ['KIT-T1551 control: tail -F of the broker finished log', 'tail -n 0 -F target/broker/finished.log', PASS],
    ['KIT-T1551 control: tail of a command\'s own output', 'cargo test -p x 2>&1 | tail -20', PASS],
    ['KIT-T1551 control: head of git output', 'git log --oneline | head -5', PASS],
    ['KIT-T1551 control: head of a scratchpad file', 'head -n 5 C:/Users/x/AppData/Local/Temp/claude/scratchpad/census.txt', PASS],
    ['KIT-T1551 control: tail of a file outside every adopted repo', `tail -n 5 ${outsideLog}`, PASS],
    ['KIT-T1551 control: head of the .ai config file', 'head -n 5 .ai/config.yml', PASS],
    ['cat of one file', 'cat crates/x/src/lib.rs', PASS],
    ['cat of one file into wc', 'cat crates/x/src/lib.rs | wc -l', PASS],
    ['KIT-T1657: cat of one file into head', 'cat hooks/hidden-command-cases.mjs | head -40', BLOCK],
    ['KIT-T1657: cat of one file into tail', 'cat crates/x/src/lib.rs | tail -n 20', BLOCK],
    ['KIT-T1657: cat of one file into a quiet sed range', 'cat crates/x/src/lib.rs | sed -n 1,40p', BLOCK],
    ['KIT-T1657: cat of one file into an awk line read', "cat crates/x/src/lib.rs | awk 'NR==5'", BLOCK],
    ['KIT-T1657 control: cat of one file into a program', 'cat crates/x/src/lib.rs | node script.mjs', PASS],
    ['KIT-T1657 control: cat of one file into tail -f', 'cat crates/x/src/lib.rs | tail -f', PASS],
    ['KIT-T1657 control: a command\'s own output into head', 'cargo test -p x 2>&1 | head -40', PASS],
    ['KIT-T1657 control: cat of two files into head', 'cat crates/x/src/lib.rs crates/x/src/main.rs | head -40', PASS],
    ['sed in-place edit', "sed -i 's/a/b/' crates/x/src/lib.rs", PASS],
    ['sed substitution print', "sed 's/a/b/' crates/x/src/lib.rs", PASS],
    ['awk field print', "awk '{print $1}' crates/x/src/lib.rs", PASS],
    ['KIT-T1600: awk NR==n line read of one file', "awk 'NR==377' scripts/t.mjs", BLOCK],
    ['KIT-T1600: awk NR range with a print body', "awk 'NR>=10 && NR<=20 {print NR\": \"$0}' crates/x/src/lib.rs", BLOCK],
    ['KIT-T1600: awk NR read after a cd chain', "cd crates && awk 'NR==5' x/src/lib.rs", BLOCK],
    ['KIT-T1600 control: awk NR read of piped output', "git log --oneline | awk 'NR==2'", PASS],
    ['KIT-T1600 control: awk NR with a field computation is not a plain read', "awk 'NR>1 {sum += $2} END {print sum}' data/a.csv", PASS],
    ['KIT-T1617: awk field print of a saved log (the w2-moves form)', "awk '{print $6, $7}' target/w2-moves.txt | sort | uniq -c | sort -rn | head", BLOCK],
    ['KIT-T1617: mawk field print of a .log file', "mawk '{print $2}' build.log", BLOCK],
    ['KIT-T1617: gawk address search of one file', "gawk '/usePhysics/' src/a.cpp", BLOCK],
    ['KIT-T1617: gawk NR line read of one file', "gawk 'NR==5' crates/x/src/lib.rs", BLOCK],
    ['KIT-T1617: awk field match against a regex', "awk '$2 ~ /usePhysics/' src/a.cpp", BLOCK],
    ['KIT-T1617: awk negated address', "awk '!/usePhysics/' src/a.cpp", BLOCK],
    ['KIT-T1617: awk address after a BEGIN block', "awk 'BEGIN { n = 0 } /usePhysics/ { n++ } END { print n }' src/a.cpp", BLOCK],
    ['KIT-T1617: awk -F with a separate value, then an address', "awk -F ',' '/usePhysics/' src/a.cpp", BLOCK],
    ['KIT-T1617: awk -v with a separate value, then a line read', "awk -v want=5 'NR==5' crates/x/src/lib.rs", BLOCK],
    ['KIT-T1617: cat of a saved log into an awk field print', "cat target/out.txt | awk '{print $2}'", BLOCK],
    ['KIT-T1617: cat of one file into a gawk address search', "cat crates/x/src/lib.rs | gawk '/usePhysics/'", BLOCK],
    ['KIT-T1617 control: awk field print of a command\'s own output', "cargo test -p x 2>&1 | awk '{print $6, $7}' | sort | uniq -c", PASS],
    ['KIT-T1617 control: a regex inside an awk action is a substitution, not a search', "awk '{ gsub(/a/, \"b\"); print }' crates/x/src/lib.rs", PASS],
    ['KIT-T1617 control: gawk field print of a source file', "gawk '{print $1}' crates/x/src/lib.rs", PASS],
    ['cargo output through grep and tail', "cargo test -p x 2>&1 | grep -E 'test result|FAILED' | tail -20", PASS],
    ['cargo output through grep -c', 'cargo build 2>&1 | grep -c warning', PASS],
    ['git log through grep', 'git log --oneline | grep physics', PASS],
    ['q output through grep', 'node scripts/q.mjs fts physics | grep -i uat', PASS],
    ['q code to grep', 'node scripts/q.mjs code usePhysics --dir src/a.cpp', PASS],
    ['git status', 'git status --short', PASS],
    ['grep of a file outside every adopted repo', `grep -n Town ${outsideLog}`, PASS],
    ['rg of a session scratchpad file', 'rg -n ramps C:/Users/x/AppData/Local/Temp/claude/scratchpad/census.txt', PASS],
    ['grep of the .ai config file (q does not index it)', 'grep uat .ai/config.yml', PASS],
    ['grep of SESSION.md', 'grep -n next .ai/SESSION.md', PASS],
    ['KIT-T1557: grep of a <dir>/*.rs glob (the index answers it by language and directory)', 'grep -n usePhysics crates/x/src/*.rs', BLOCK],
    ['KIT-T1557: grep of a glob after a cd (the ticket form)', 'cd crates/x && grep -n "pub fn rules" -A8 src/*.rs', BLOCK],
    ['KIT-T1557 control: a glob with a directory wildcard has no exact index answer', 'grep -n vs_main assets/*/shaders/*.wgsl', PASS],
    ['KIT-T1630: a Rust glob with a directory wildcard goes to code-graph', 'grep -n usePhysics crates/*/src/*.rs', BLOCK],
    ['KIT-T1638: grep -c of a saved log, quoted alternation', "grep -c 'test result|FAILED' target/t.txt", BLOCK],
    ['KIT-T1638: grep -cE of a saved log', "grep -cE 'FAIL|passed' target/t.txt", BLOCK],
    ['KIT-T1638: grep -E -c of a saved log', "grep -E -c 'FAIL|passed' target/t.txt", BLOCK],
    ['KIT-T1638: grep -l of a saved log', 'grep -l ERROR target/t.txt', BLOCK],
    ['KIT-T1638: grep -q of a saved log', 'grep -q ERROR target/t.txt', BLOCK],
    ['KIT-T1638: grep --count of a saved log', 'grep --count ERROR target/t.txt', BLOCK],
    ['KIT-T1638: grep -c of a saved log with no extension', 'grep -c ERROR target/debug/build-output', BLOCK],
    ['KIT-T1638: grep -c of a saved log after a semicolon', 'wc -l target/t.txt; grep -c ERROR target/t.txt', BLOCK],
    ['KIT-T1638: grep -c of a saved log after &&', 'cd crates && grep -c "test result" ../target/t.txt', BLOCK],
    ['KIT-T1638: grep -c of a saved log into head', 'grep -c ERROR target/t.txt | head -1', BLOCK],
    ['KIT-T1638: grep -c of a saved log, stderr dropped', 'grep -c ERROR target/t.txt 2>/dev/null', BLOCK],
    ['KIT-T1638: grep -c of a saved log, stderr merged', 'grep -c ERROR target/t.txt 2>&1', BLOCK],
    ['KIT-T1638: grep -q of a saved log, output dropped', 'grep -q ERROR target/t.txt > /dev/null', BLOCK],
    ['KIT-T1638: grep -c of a saved log fed by an input redirect', 'grep -c ERROR < target/t.txt', BLOCK],
    ['KIT-T1638: grep -c of a saved .err log', 'grep -c error target/t1600-err.err', BLOCK],
    ['KIT-T1638: grep -c of a saved log with -e', 'grep -c -e ERROR target/t.txt', BLOCK],
    ['KIT-T1638 control: a command\'s own output into grep -c, stderr dropped', 'cargo build 2>&1 | grep -c warning 2>/dev/null', PASS],
    ['KIT-T1638 control: a command\'s own output into grep -q', 'git status --short | grep -q scripts', PASS],
    ['KIT-T1638 control: a grep with no file operand and an output redirect', 'cargo build 2>&1 | grep -c warning > target/count.txt', PASS],
  ];
  for (const [name, command, want] of verdicts) ok(`KIT-T1342: ${name} (${want === BLOCK ? 'blocks' : 'passes'})`, gate(command).code === want);

  const exact = (command) => gate(command).out;
  ok('the grep block names q code with the pattern and --dir <file>', /code usePhysics --dir crates\/x\/src\/lib\.rs\n/.test(exact('grep -n usePhysics crates/x/src/lib.rs')));
  ok('the rg block carries -i and the regex flag', /code 'foo\|bar' --regex -i --dir docs\/guide\.md\n/.test(exact("rg -i 'foo|bar' docs/guide.md")));
  ok('the grep -E block carries the regex flag', /code 'foo\|bar' --regex -i --dir docs\/guide\.md\n/.test(exact("grep -n -E -i 'foo|bar' docs/guide.md")));
  ok('the grep -c block carries -c', /code ERROR --dir target\/build\.log -c\n/.test(exact('grep -c ERROR target/build.log')));
  ok('a flag q has no form for still names the pattern and --dir', /code usePhysics --dir crates\/x\/src\/lib\.rs\n/.test(exact('grep -v usePhysics crates/x/src/lib.rs')));
  ok('the sed block names the address pattern as a regex', /code usePhysics --regex --dir src\/a\.cpp\n/.test(exact("sed -n '/usePhysics/p' src/a.cpp")));
  ok('the cat-into-grep block names the fed file', /code fn --dir crates\/x\/src\/lib\.rs\n/.test(exact('cat crates/x/src/lib.rs | grep fn')));
  const catHead = exact('cat crates/x/src/lib.rs | head -40');
  ok('KIT-T1657: the cat-into-head block leads with the Read tool on the fed file', /line-range read/.test(catHead) && catHead.indexOf('Read tool: file_path "crates/x/src/lib.rs"') > 0 && catHead.indexOf('Read tool: file_path') < catHead.indexOf('To search it'), catHead);
  const catLogTail = exact('cat target/out.txt | tail -n 30');
  ok('KIT-T1657: a cat of a log into tail leads with q code on that log', catLogTail.indexOf("code 'FAIL|panicked|test result' --regex --dir target/out.txt") > 0 && catLogTail.indexOf("code 'FAIL|panicked|test result'") < catLogTail.indexOf('Read tool: file_path'), catLogTail);
  ok('the PowerShell block names the pattern and --dir', /code fn --regex --dir 'crates\\x\\src\\lib\.rs'\n/.test(gate('Select-String -Path crates\\x\\src\\lib.rs -Pattern fn', 'PowerShell').out));
  const regBlock = exact('grep -n reset_forces ~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/bevy_pbr-0.16.0/src/lib.rs');
  ok('a registry file names q code --registry <crate>', /code reset_forces --registry bevy_pbr-0\.16\.0\n/.test(regBlock));
  ok('a vendored file names the vendored crate', /code extrude --registry manifold-rs\n/.test(exact('rg extrude rapid-game/rust/vendor/manifold-rs/src/lib.rs')));
  const block = exact('grep -n usePhysics crates/x/src/lib.rs');
  ok('the block names Read, the allowed forms and its check id', /Read tool/.test(block) && /own output/.test(block) && /one-file-search/.test(block) && /HARD STOP/.test(block));
  ok('the block no longer advises a plain grep of one file', !/stays a plain|is allowed/.test(block));

  // KIT-T1439: a chain that writes a log by redirect, then searches or reads it, is refused whole; the block says so first.
  const written = exact('node hooks/x.test.mjs > target/t1594-before.txt 2>&1; echo exit=$?; grep -E "FAIL|passed" target/t1594-before.txt | head');
  ok('KIT-T1439: a log written and grepped in one chain leads with "Nothing ran" and the one-call filter of the producer',
    /Nothing ran: the gate refuses the whole command/.test(written) && written.includes("One call, the producer's own output filtered:  node hooks/x.test.mjs 2>&1 | grep -E 'FAIL|passed'"));
  ok('KIT-T1439: it also names the keep-the-log route, producer then the q code call on the log',
    /Or keep the log: run {2}node hooks\/x\.test\.mjs > target\/t1594-before\.txt 2>&1; echo exit=\$\? {2}then node ".*q\.mjs" code .*--dir target\/t1594-before\.txt\./.test(written));
  const afterCdChain = exact('cd crates && mkdir -p target && node x.test.mjs > target/t.txt 2>&1; echo exit=$?; grep -E "FAIL|passed" target/t.txt');
  ok('KIT-T1439: the rewrite keeps the segments ahead of the producer (a leading cd and mkdir)',
    afterCdChain.includes("cd crates && mkdir -p target && node x.test.mjs 2>&1 | grep -E 'FAIL|passed'"));
  const tailed = exact('cargo test -p x > target/out.txt 2>&1 ; tail -n 30 target/out.txt');
  ok('KIT-T1439: a log written then tailed in one chain names the tail filter and the Read tool',
    tailed.includes('cargo test -p x 2>&1 | tail -n 40') && tailed.includes('then the Read tool on target/out.txt'));
  const w2 = exact("cd rust && (cargo test -p t --test pairs -- --nocapture 2>&1 | grep -E 'W2 move' > target/w2-moves.txt); wc -l target/w2-moves.txt; awk '{print $6, $7}' target/w2-moves.txt | sort | uniq -c");
  ok('KIT-T1617: an awk over a log written in the same chain names the awk program as the inline filter of the producer',
    w2.includes("One call, the producer's own output filtered:") && w2.includes("2>&1 | awk '{print $6, $7}'") && /Read tool/.test(w2));
  ok('KIT-T1617: the rewrite keeps a stderr merge inside the producer, so its stderr still passes its own filter',
    w2.includes("--nocapture 2>&1 | grep -E 'W2 move' )"));
  ok('KIT-T1439 control: a grep of a log no segment writes carries no "Nothing ran" lead',!/Nothing ran/.test(exact('grep -c ERROR target/build.log')));
  ok('KIT-T1439 control: a redirect into another file is not the producer', !/Nothing ran/.test(exact('cargo build > target/a.txt 2>&1; grep -c ERROR target/build.log')));

  mkdirSync(join(repo, 'crates', 'x', 'src'), { recursive: true });
  const outsideDir = slashed(outside);
  ok('a cd outside every repo then a grep of a bare file name passes', gate(`cd ${outsideDir} && grep -n Town run.log`).code === PASS);
  ok('a cd outside every repo then rg of a bare file name passes', gate(`cd ${outsideDir} && rg Town run.log`).code === PASS);
  const afterCd = gate('cd crates && grep -n fn x/src/lib.rs');
  ok('a cd into a repo directory then a grep blocks and the q line holds the absolute path', afterCd.code === BLOCK && /--dir '?[^\n]*\/crates\/x\/src\/lib\.rs'?\n/.test(afterCd.out) && /--dir '?(?:[A-Za-z]:)?\//.test(afterCd.out));
  const unresolved = gate('grep -c "test result" "$TEMP/run.log"');
  ok('an unassigned variable path blocks and the block names the variable', unresolved.code === BLOCK && /\$TEMP\/run\.log is a shell variable/.test(unresolved.out));
  ok('a variable assigned as one literal outside every repo passes', gate(`S=${outsideLog}; grep -c ERROR $S`).code === PASS);

  const grepTool = (tool_input, cwd = repo) => hook('query-gate.mjs', { tool_name: 'Grep', tool_input }, cwd).code;
  ok('control: the Grep tool on ONE file passes', grepTool({ pattern: 'usePhysics', path: 'crates/x/src/lib.rs' }) === PASS);
  mkdirSync(join(repo, 'immortal-shop', 'pkg.v1'), { recursive: true });
  writeFileSync(join(repo, 'immortal-shop', 'Dockerfile'), 'FROM node\nENV A=1\n');
  writeFileSync(join(repo, 'Makefile'), 'all:\n');
  ok('KIT-T1693: the Grep tool on ONE extensionless file (Dockerfile, relative) passes', grepTool({ pattern: 'env', path: 'immortal-shop/Dockerfile' }) === PASS);
  ok('KIT-T1693: the Grep tool on ONE extensionless file (Dockerfile, absolute) passes', grepTool({ pattern: 'env', path: slashed(join(repo, 'immortal-shop', 'Dockerfile')) }) === PASS);
  ok('KIT-T1693: the Grep tool on the Makefile passes', grepTool({ pattern: 'all', path: 'Makefile' }) === PASS);
  ok('KIT-T1693 control: the Grep tool on a directory still blocks as source discovery', grepTool({ pattern: 'env', path: 'immortal-shop' }) === BLOCK);
  ok('KIT-T1693 control: the Grep tool on a directory whose name has a dot still blocks', grepTool({ pattern: 'env', path: 'immortal-shop/pkg.v1' }) === BLOCK);
  ok('KIT-T1693 control: the Grep tool on the directory beside the Dockerfile still blocks', grepTool({ pattern: 'env', path: slashed(join(repo, 'immortal-shop')) }) === BLOCK);
  ok('control: the Read tool is never judged', hook('query-gate.mjs', { tool_name: 'Read', tool_input: { file_path: 'crates/x/src/lib.rs' } }, repo).code === PASS);
  ok('control: an unadopted repo is never gated', hook('query-gate.mjs', { tool_name: 'Bash', tool_input: { command: 'grep -n x src/lib.rs' } }, unadopted).code === PASS);
  ok('control: a tree-wide grep still blocks as source discovery', /grepping the source tree/.test(exact('grep -rn usePhysics src/')));
  ok('control: an item-file grep still blocks as store-grep', /work store/.test(exact('grep uat .ai/tickets/KIT-T001.md')));

  writeFileSync(join(repo, '.claude-kit-ignore.yaml'), 'one-file-search:\n  - docs/generated/**\n');
  mkdirSync(join(repo, 'docs', 'generated'), { recursive: true });
  ok('the ignore file excludes a path under the check id', gate('grep -n x docs/generated/api.md').code === PASS);
  ok('the ignore file leaves other paths blocked', gate('grep -n x docs/guide.md').code === BLOCK);
} finally {
  cleanup();
}
done();

// The payloads of the query-gate test files, each command literal as its test spells it, so JavaScript reads the escapes.
// `v` holds the fixture's folders. A row is { c: command, t: tool, i: tool_input, in: folder }.
import { hiddenBehindQuotes } from '../../../../../hooks/hidden-command-cases.mjs';

export default (v) => {
  const { repo, other, unadopted, ignored, scratch, registered, holder } = v;
  const slashed = (p) => p.replace(/\\/g, '/');
  const outsideLog = slashed(`${scratch}/run.log`);
  const logTxt = slashed(`${scratch}/u9.txt`);
  const logBare = slashed(`${scratch}/u9`);
  const inOther = slashed(`${other}/notes/log`);
  const bash = (c, extra = {}) => ({ c, t: 'Bash', ...extra });
  const ps = (c) => ({ c, t: 'PowerShell' });
  const grep = (i, extra = {}) => ({ t: 'Grep', i, ...extra });
  const SP = String.raw`C:\Users\me\AppData\Local\Temp\claude\scratchpad`;
  const escapedFilter = 'cargo test -p dirt-empire 2>&1 | grep -E "test result|\\"Ambiguous shell quoting\\"|FAILED" | tail -20';
  const singleQuoted = 'cargo test -p dirt-empire 2>&1 | grep -E \'test result|"Ambiguous shell quoting"|FAILED\' | tail -20';
  const regCrate = '~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/rapier3d-0.25.1';

  // query-gate.test.mjs
  const main = [
    'grep -rn "physics" .ai/decisions/', 'find .ai/tickets -name "*.md"', 'grep -rn "PhysicsSim" src/', 'rg PhysicsSim',
    'grep -rn "rayon\\|ComputeTaskPool" engine/src engine/Cargo.toml', 'grep -rn "chunk\\|plant" .ai/tickets',
    'grep -rn "physics" .ai/tickets', 'grep -rn --include="*.md" "Handoff" .ai', "rg --glob '.ai/tickets/*.md' Handoff",
    'cd .ai/tickets && grep -n Handoff RDG-T094-x.md', 'cd .ai && grep -rn Handoff tickets', 'cd .ai/tickets && sed -n 1,40p RDG-T094-x.md',
    'cd src && grep -n Handoff main.ts', 'grep -n Handoff notes.ai', 'q show RDG-T094 > t.txt; grep -n Handoff t.txt',
    'grep -rn PhysicsSim', 'node -e "console.log(\\"x\\")"', hiddenBehindQuotes('grep -rn "PhysicsSim" src/')[0],
    hiddenBehindQuotes('grep -rn "PhysicsSim" src/')[1], "git commit -q -F - <<'EOF'\nfix: ancestors' grep -rn x src/ .ai/tickets\nEOF",
    "bash <<'EOF'\ngrep -rn \"PhysicsSim\" src/\nEOF", "git commit -q -F - <<'EOF'\nmsg\nEOF\ngrep -rn \"PhysicsSim\" src/",
    "node -e 'const s=fs.readFileSync(p,\"utf8\").replace(/\\x27/g,\"\\\\\"\").replace(\"use grep -r\",\"use q\")'",
    't comment KIT-T1 "saw \\"grep -r src\\" blocked"', 'echo \\" ; sed -n 1p .ai/tickets/a.md .ai/tickets/b.md ; echo \\"',
    'git grep usePhysics', 'rg --include=*.ts "useState" src/', 'grep -n "notes/ or .ai/ paths" crates/x/src/fly_probe.rs',
    'grep -rn "notes/" src/', 'grep -rn "fly_probe" .ai/tickets/', 'Select-String -Path .ai\\tickets\\* -Pattern x',
    'grep -rn \\"PhysicsSim\\" src/', 'grep -rn \\"physics\\" .ai/decisions/', "echo $'a\\'' ; grep -rn x src/ ; echo $'\\''",
    'find . -name "*.ts"', "find assets/meshes -name '*raider*'", 'cat .ai/decisions/HOD-D004.md', 'sed -n 1,5p .ai/tickets/KIT-T001.md',
    'grep uat .ai/tickets/KIT-T001.md', 'grep -n -i -A25 "Handoff" .ai/tickets/GG-T190*.md', 'grep -c "Handoff B2-lane-reuse" .ai/tickets/GG-T190*.md',
    'sed -n 1,40p .ai/inbox/*2026-11-09-2142*', 'sed -n 1,40p .ai/tickets/GG-T190*.md', "sed -n '/Handoff/p' .ai/tickets/KIT-T001.md",
    "awk '/uat/' .ai/decisions/KIT-D001.md", 'cat .ai/tickets/KIT-T001.md | grep uat', 'sed -n 1,40p .ai/tickets/KIT-T001.md | grep uat',
    'Select-String -Path .ai/tickets/KIT-T001.md -Pattern uat', "q show KIT-T001 | sed -n '/Notes/,/History/p' | grep -n uat",
    'q show KIT-T001 | sed -n /Notes/,/History/p | grep uat', 'node scripts/q.mjs show KIT-T001 | sed -n 1,40p | grep -i uat',
    "sed -e '/Notes/p' .ai/tickets/KIT-T001.md | grep uat", 'q show KIT-T001 | grep uat .ai/tickets/KIT-T001.md',
    'cat .ai/tickets/KIT-T001.md', 'sed -n 1,40p .ai/tickets/KIT-T001.md', 'git log | grep tickets', 'grep todo src/notes/api.md',
    'grep -c "Handoff" .ai/tickets/GG-T190*.md', "cat >> memory.md <<'EOF'\nsee .ai/decisions/HOD-D004.md\nEOF",
    'ls .ai/decisions | tail -5 && cat .ai/decisions/HOD-D004.md', 'grep usePhysics src/main.ts', 'rg usePhysics src/main.ts',
    'git log --oneline | grep physics', 'node scripts/q.mjs sql "select 1" | grep x', 'true || grep -rn x .ai/decisions/',
    'git log | grep x; grep -rn secret .ai/decisions/', 'echo x | grep -rn y .ai/tickets/', 'git ls-files | xargs grep -r usePhysics src/',
    'cat src/tickets/parser.ts', 'grep -rn x D:/data/projects/foo/tickets/', 'grep -rn x tickets/', 'git log --oneline | grep -i decisions',
    "npm test | select-string -pattern '^(all pass|\\d+ FAIL)'", 'git log | grep src/notes', 'cat .ai/config.yml',
    "sed -n '1,80p' .ai/config.yml", 'head -n 40 .ai/SESSION.md', 'grep uat .ai/config.yml', 'cat .ai/config.yml .ai/SESSION.md',
    'grep -rn "set_environment" --include=*.rs src/', 'grep -rn "terrain" --include=*.wgsl src/shaders/', 'rg -t rust "fn spawn"',
    'rg -v -t rust "fn spawn"', 'rg -v --include=*.rs "fn spawn"', 'rg -v -t py "def spawn"', 'find . -name "*.rs"', 'find . -name "*.wgsl"',
    'rg --include=*.rs "impl Vehicle"', 'rg --include=*.ts "PhysicsSim"', 'rg PhysicsBody', 'rg -v --include=*.ts "PhysicsSim"',
    'Get-ChildItem -Recurse D:\\dev\\claude-kit-data\\projects\\gridiron-blitz', 'find D:/dev/claude-kit-data/projects -name "*.md"',
    'Get-ChildItem -Recurse .ai/tickets', 'rg foo src/', 'find src -name "*.ts"', 'grep -rn useState src/', 'grep -rn x .ai/inbox/',
    'grep ids .ai/config.yml', 'grep key .ai/config.yml', 'node scripts/q.mjs governing src/main.ts',
    'node scripts/code-graph.mjs --query defines PhysicsSim', 'npm run build', 'node t.mjs status X review | tail -1\ngit add .ai/tickets/KIT-T1*',
    'node cap.mjs x 2>&1 | tail -1; mv .ai/inbox/a.md .ai/inbox/triaged/', 'echo hi\ngrep -rn physics .ai/decisions/',
    `rg -t rust "reset_forces" ${regCrate}`, 'grep -rn "wake" ~/.cargo/registry/src/*/avian3d-0.7.0/src', 'rg "extrude" rapid-game/rust/vendor/manifold-rs',
    'rg foo ~/.cargo/registry/src', `grep -n reset_forces ${regCrate}/src/lib.rs`, 'cargo tree | grep vendor',
    `grep -n foo ${SP}\\run.log`, `Select-String -Path ${SP}\\run.log -Pattern foo`, `Select-String -Path "${SP}\\run.log" -Pattern "foo"`,
    `grep -rn foo ${SP}`, `Select-String -Path ${SP}\\* -Pattern foo`, 'grep -rn foo src/', 'Select-String -Path $l -Pattern "foo"',
    "sls -Path $log -Pattern 'ERROR|FAIL'", 'Select-String -Path src\* -Pattern foo', 'Select-String -Path src\\* -Pattern foo -Recurse',
  ].map((c) => bash(c));
  const mainOther = [
    bash('grep -rn secret .ai/', { in: unadopted }),
    bash(escapedFilter), bash(escapedFilter, { t: '' }), ps(escapedFilter), bash(singleQuoted), ps(singleQuoted),
    grep({ pattern: 'PhysicsSim' }), grep({ pattern: 'PhysicsSim', path: 'src' }), grep({ pattern: 'physics', path: '.ai/decisions' }),
    grep({ pattern: 'foo', path: 'src/main.ts' }), grep({ pattern: 'foo', path: '.ai/SESSION.md' }), grep({ pattern: 'foo', path: SP }),
    grep({ pattern: 'PhysicsSim' }, { in: unadopted }), grep({ pattern: 'FAIL|passed', path: 'target/logs' }),
  ];

  // query-gate-one-file.test.mjs
  const oneFile = [
    'grep -n usePhysics crates/x/src/lib.rs', 'rg usePhysics docs/guide.md', 'grep -n vs_main assets/shaders/road.wgsl', 'grep -n bevy Cargo.toml',
    'grep -c ERROR target/build.log', 'grep -v usePhysics crates/x/src/lib.rs', 'grep -rn usePhysics src/a.cpp', 'grep -n usePhysics src/a.cpp src/b.h',
    'git grep -n usePhysics -- src/a.cpp', "sed -n '/usePhysics/p' src/a.cpp", "awk '/usePhysics/' src/a.cpp", 'cat crates/x/src/lib.rs | grep -n fn',
    'sed -n 1,80p crates/x/src/lib.rs | grep -n fn', "cat src-tauri/Cargo.toml | sed -n '/dependencies/,$p' ; git --version",
    "cat crates/x/src/lib.rs | awk '/usePhysics/'", "cargo metadata | sed -n '/name/p'", "cat crates/x/src/lib.rs | sed 's/a/b/'",
    'FOO=1 grep -n fn crates/x/src/lib.rs', 'cd crates && grep -n fn x/src/lib.rs', 'sed -n 1,40p crates/x/src/lib.rs', "sed -n '12p' crates/x/src/lib.rs",
    'head -n 40 docs/guide.md', 'tail -n 20 crates/x/src/lib.rs', 'cargo test -p x > target/out.txt 2>&1 ; tail -n 30 target/out.txt',
    'tail -5 target/out.txt', 'tail -f target/out.txt', 'tail -n 0 -F target/broker/finished.log', 'cargo test -p x 2>&1 | tail -20',
    'git log --oneline | head -5', 'head -n 5 C:/Users/x/AppData/Local/Temp/claude/scratchpad/census.txt', `tail -n 5 ${outsideLog}`,
    'head -n 5 .ai/config.yml', 'cat crates/x/src/lib.rs', 'cat crates/x/src/lib.rs | wc -l', 'cat hooks/hidden-command-cases.mjs | head -40',
    'cat crates/x/src/lib.rs | tail -n 20', 'cat crates/x/src/lib.rs | sed -n 1,40p', "cat crates/x/src/lib.rs | awk 'NR==5'",
    'cp $(ls -t target/x-*.exe | head -1) crates/x/src/lib.rs', 'x=$(git log --oneline | tail -1) crates/x/src/lib.rs', 'cat crates/x/src/lib.rs | node script.mjs','cat crates/x/src/lib.rs | tail -f', 'cargo test -p x 2>&1 | head -40',
    'cat crates/x/src/lib.rs crates/x/src/main.rs | head -40', "sed -i 's/a/b/' crates/x/src/lib.rs", "sed 's/a/b/' crates/x/src/lib.rs",
    "awk '{print $1}' crates/x/src/lib.rs", "awk 'NR==377' scripts/t.mjs", "awk 'NR>=10 && NR<=20 {print NR\": \"$0}' crates/x/src/lib.rs",
    "cd crates && awk 'NR==5' x/src/lib.rs", "git log --oneline | awk 'NR==2'", "awk 'NR>1 {sum += $2} END {print sum}' data/a.csv",
    "awk '{print $6, $7}' target/w2-moves.txt | sort | uniq -c | sort -rn | head", "mawk '{print $2}' build.log", "gawk '/usePhysics/' src/a.cpp",
    "gawk 'NR==5' crates/x/src/lib.rs", "awk '$2 ~ /usePhysics/' src/a.cpp", "awk '!/usePhysics/' src/a.cpp",
    "awk 'BEGIN { n = 0 } /usePhysics/ { n++ } END { print n }' src/a.cpp", "awk -F ',' '/usePhysics/' src/a.cpp", "awk -v want=5 'NR==5' crates/x/src/lib.rs",
    "cat target/out.txt | awk '{print $2}'", "cat crates/x/src/lib.rs | gawk '/usePhysics/'", "cargo test -p x 2>&1 | awk '{print $6, $7}' | sort | uniq -c",
    "awk '{ gsub(/a/, \"b\"); print }' crates/x/src/lib.rs", "gawk '{print $1}' crates/x/src/lib.rs", "cargo test -p x 2>&1 | grep -E 'test result|FAILED' | tail -20",
    'cargo build 2>&1 | grep -c warning', 'node scripts/q.mjs fts physics | grep -i uat', 'node scripts/q.mjs code usePhysics --dir src/a.cpp',
    'git status --short', `grep -n Town ${outsideLog}`, 'rg -n ramps C:/Users/x/AppData/Local/Temp/claude/scratchpad/census.txt', 'grep -n next .ai/SESSION.md',
    'grep -n usePhysics crates/x/src/*.rs', 'cd crates/x && grep -n "pub fn rules" -A8 src/*.rs', 'grep -n vs_main assets/*/shaders/*.wgsl',
    'grep -n usePhysics crates/*/src/*.rs', "grep -c 'test result|FAILED' target/t.txt", "grep -cE 'FAIL|passed' target/t.txt",
    "grep -E -c 'FAIL|passed' target/t.txt", 'grep -l ERROR target/t.txt', 'grep -q ERROR target/t.txt', 'grep --count ERROR target/t.txt',
    'grep -c ERROR target/debug/build-output', 'wc -l target/t.txt; grep -c ERROR target/t.txt', 'cd crates && grep -c "test result" ../target/t.txt',
    'grep -c ERROR target/t.txt | head -1', 'grep -c ERROR target/t.txt 2>/dev/null', 'grep -c ERROR target/t.txt 2>&1', 'grep -q ERROR target/t.txt > /dev/null',
    'grep -c ERROR < target/t.txt', 'grep -c error target/t1600-err.err', 'grep -c -e ERROR target/t.txt', 'cargo build 2>&1 | grep -c warning 2>/dev/null',
    'git status --short | grep -q scripts', 'cargo build 2>&1 | grep -c warning > target/count.txt', "rg -i 'foo|bar' docs/guide.md",
    "grep -n -E -i 'foo|bar' docs/guide.md", 'cat target/out.txt | tail -n 30',
    'grep -n reset_forces ~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/bevy_pbr-0.16.0/src/lib.rs',
    'rg extrude rapid-game/rust/vendor/manifold-rs/src/lib.rs',
    'node hooks/x.test.mjs > target/t1594-before.txt 2>&1; echo exit=$?; grep -E "FAIL|passed" target/t1594-before.txt | head',
    'cd crates && mkdir -p target && node x.test.mjs > target/t.txt 2>&1; echo exit=$?; grep -E "FAIL|passed" target/t.txt',
    "cd rust && (cargo test -p t --test pairs -- --nocapture 2>&1 | grep -E 'W2 move' > target/w2-moves.txt); wc -l target/w2-moves.txt; awk '{print $6, $7}' target/w2-moves.txt | sort | uniq -c",
    'cargo build > target/a.txt 2>&1; grep -c ERROR target/build.log', `cd ${slashed(scratch)} && grep -n Town run.log`, `cd ${slashed(scratch)} && rg Town run.log`,
    'grep -c "test result" "$TEMP/run.log"', `S=${outsideLog}; grep -c ERROR $S`,
  ].map((c) => bash(c));
  const oneFileOther = [
    ps('Select-String -Path crates\\x\\src\\lib.rs -Pattern fn'),
    grep({ pattern: 'usePhysics', path: 'crates/x/src/lib.rs' }), grep({ pattern: 'env', path: 'immortal-shop/Dockerfile' }),
    grep({ pattern: 'env', path: slashed(`${repo}/immortal-shop/Dockerfile`) }), grep({ pattern: 'all', path: 'Makefile' }),
    grep({ pattern: 'env', path: 'immortal-shop' }), grep({ pattern: 'env', path: 'immortal-shop/pkg.v1' }),
    grep({ pattern: 'env', path: slashed(`${repo}/immortal-shop`) }),
    { t: 'Read', i: { file_path: 'crates/x/src/lib.rs' } }, bash('grep -n x src/lib.rs', { in: unadopted }),
    bash('grep -n x docs/generated/api.md', { in: ignored }), bash('grep -n x docs/guide.md', { in: ignored }),
  ];

  // query-gate-tool.test.mjs
  const PATTERNS = ["plan's uv", "it's the plan's", "users'", 'say "hi"', `it's "x"`, 'a\\sb', 'end$', "it's$", 'a`b', "^error|can't", 'foo\\[0\\]'];
  const tool = PATTERNS.flatMap((pattern) => [
    grep({ pattern, path: logTxt }), grep({ pattern, path: logBare }), grep({ pattern }), grep({ pattern, path: `${repo}/crates` }),
    grep({ pattern, path: scratch, glob: '**/*.md' }),
  ]);
  const toolOther = [
    grep({ pattern: "plan's", path: logTxt, glob: '*.txt', '-i': true, type: 'rust' }), grep({ pattern: 'x', path: logTxt, glob: "it's*.txt" }),
    grep({ pattern: "it's", path: 'crates/a/src' }), grep({ pattern: "it's", path: slashed(scratch) }), grep({ pattern: "it's", path: 'crates/a/src/lib.rs' }),
    grep({ pattern: 'KIT-T1', path: SP, glob: '*.{txt,md}' }),
    grep({ pattern: 'KIT-T1', path: String.raw`C:\Users\Chris Sparks\AppData\Local\Temp\claude\d87a\bf05\scratchpad`, glob: '*.md' }),
    grep({ pattern: 'KIT-T1', path: `${repo}/crates`, glob: '**/*.rs' }), grep({ pattern: 'KIT-T1', glob: '**/*.mjs' }),
    grep({ pattern: 'x', path: `${repo}/crates`, glob: `${SP}/*.txt` }), bash(`rg -g '**/*.txt' KIT-T1 ${slashed(SP)}`),
    bash(`S=${logTxt}; rg 'it''s' "$S"`), bash(`S=${logTxt}; rg "it's" "$S"`), bash(`S=${logTxt}; rg 'it'"'"'s' "$S"`), bash(`rg "plan's" ${logTxt}`),
    bash(`grep -rn "plan's" ${logTxt}`), ps(`$S = '${logTxt}'; rg 'it''s' $S`), ps(`$S = '${logTxt}'; rg "it's" $S`), ps(`rg 'it''s' '${logTxt}'`),
    bash(`rg 'it''s' crates/`), bash(`rg "it's" $S`), bash(`false && S=${logTxt}; rg "it's" "$S"`), ps('rg "a`"b" $S'), bash(`rg 'it's $S`),
    ps(`rg 'it''s' crates/`), grep({ pattern: "it's plan" }),
  ];

  // query-gate-pipes.test.mjs
  const pipes = [
    "find crates -name '*.rs' | xargs grep -n fn", 'git ls-files crates | xargs grep -n fn', 'ls crates | xargs grep -n fn',
    "find crates -name '*.rs' | xargs cat | grep -n fn", 'git ls-files crates | xargs cat | grep fn', 'cat crates/rdg-world/src/*.rs | grep -n fn',
    'cat crates/*/src/*.rs | grep -n fn | cut -d: -f1', 'head -n 5 crates/*/src/lib.rs | grep fn', 'tail -n 20 crates/*/src/lib.rs | grep fn',
    'rg --files crates | xargs grep fn', "cargo test -p rdg-world 2>&1 | grep -E 'test result|FAILED' | tail -20", 'cargo test -p rdg-world 2>&1 | head -50',
    'cargo test -p rdg-world 2>&1 | cut -c1-120 | tail -20', 'cargo test -p rdg-world 2>&1 | wc -l', 'q code foo | head -20',
    'cat crates/rdg-world/src/lib.rs | wc -l', 'git log --oneline | head -n 40', 'cat crates/road-generator/assets/roads/roads.ron',
    'cat crates/a/src/lib.rs crates/b/src/lib.rs | grep fn', 'ls crates/rdg-world/src', 'ls rapid-game/rust/roads/rg-roadworks/src | wc -l',
    'ls -R crates | grep -i rs', 'wc -l crates/rdg-world/src/*.rs', 'wc -l rapid-game/rust/roads/rg-roadworks/src/*.rs | tail -1',
    "find crates -name '*.rs' | wc -l", "find crates -name '*.rs' | xargs wc -l", 'cat target/*.log | grep ERROR', "find target -name '*.log' | xargs grep ERROR",
    'cat C:/Users/x/scratchpad/*.txt | grep ramps', 'grep -E "census|ramps" C:/Users/x/scratchpad/census.txt',
    'cargo run 2>&1 | grep -E "ramps|bridges" > C:/Users/x/scratchpad/census.txt', 'cat crates/rdg-world/src/lib.rs | grep -n fn',
    'tail -n 100 crates/rdg-world/src/lib.rs | grep fn', 'grep -n fn crates/rdg-world/src/lib.rs | head -20', 'grep -n useState src/*.ts',
    'grep -n usage docs/*.md', 'grep -n fn crates/rdg-world/src/*.rs', 'grep -n useState src/App.ts', 'head -n 40 crates/rdg-world/src/lib.rs',
  ].map((c) => bash(c));
  const pipesOther = [
    ps('Get-ChildItem -Recurse crates -Filter *.rs | Select-String fn'), ps('gci crates\\*.rs | sls fn'),
    ps('Get-Content crates\\rdg-world\\src\\*.rs | Select-String fn'), ps('Get-ChildItem -Recurse crates | Get-Content | Select-String fn'),
    ps('cargo test 2>&1 | Select-String FAILED'), ps('Get-ChildItem crates | Select-Object Name'),
    ps('Select-String -Path crates\\rdg-world\\src\\lib.rs -Pattern fn'), ps('Get-Content crates\\rdg-world\\src\\lib.rs | Select-String fn'),
    bash('cat crates/*/src/*.rs | grep fn', { in: unadopted }),
  ];

  // build-log, chained-refusal, finished-log, loop-body, loop-glob, replacement
  const more = [
    'grep -n "error" target/spansbuild3-err.txt', 'grep error build.log', 'cargo test -p x > target/t.txt 2>&1; grep FAIL target/t.txt',
    'tail -n 40 target/t.txt', 'cargo test -p x > target/t.txt 2>&1; tail -n 40 target/t.txt',
    `awk '{print NR": "substr($0,1,260)}' target/pin7-launch-release.txt | sed -n '20,70p'`, `awk '{print substr($0,1,200)}' target/run.log | head -n 40`,
    `awk '/error/' target/run.log`, 'grep -n "fn main" src/main.rs', 'head -n 20 src/main.rs',
    'head -n 40 src/notes.cpp && git stash list', 'git stash list; git status --short; grep -n usePhysics src/notes.cpp', 'head -n 40 src/notes.cpp',
    'cd src && head -n 5 notes.cpp', 'cat src/notes.cpp | grep foo', 'head -n 5 src/notes.cpp | wc -l',
    'tail -n 0 -F target/broker/finished.log | grep --line-buffered -E "j-1|j-2"', 'tail -f target/broker/finished.log | grep --line-buffered j-1',
    'tail --follow=name target/broker/finished.log | grep --line-buffered j-1', 'tail -n 0 -F target/broker/build.log | grep --line-buffered -E "error|warning"',
    'tail -n 0 -F logs/finished.log | grep --line-buffered j-1', 'tail -n 200 target/broker/finished.log | grep j-1',
    'ls -t target/broker | head; tail -5 target/broker/finished.log; which builds', 'grep j-1 target/broker/finished.log',
    'for f in a b; do tail -n 1 src/t.cpp; done', 'for f in a b; do tail -n 1 target/t-$f.txt; done', 'if true; then head -n 3 src/t.cpp; fi',
    'while read x; do grep -n foo src/t.cpp; done', 'for f in a b; do node run.mjs $f 2>&1 | tail -n 1; done', 'for f in a b; do echo $f; done',
    'for f in agents/*.md; do echo "$f: $(grep -c \'Search with bare .q.\' $f)"; done', 'for f in agents/*.md; do grep -c "Search with" "$f"; done',
    'for f in agents/*.md; do grep -c x $f; done', 'for f in crates/*/src/lib.rs; do rg -n fn "$f"; done', 'for f in docs/*.md; do grep -l todo ${f}; done',
    'for f in docs/a.md docs/b.md; do grep -c todo "$f"; done', 'for f in $(ls docs); do grep -c todo docs/$f; done', 'for f in $(ls docs); do grep -c todo $f; done',
    'find src -name "*.rs" | while read f; do grep -c fn "$f"; done', 'ls docs/*.md | while read f; do grep -c todo "$f"; done',
    "for f in src/*.js; do awk '/foo/' \"$f\"; done", "for f in src/*.js; do sed -n '/foo/p' \"$f\"; done", 'for f in .ai/tickets/*.md; do grep -c todo "$f"; done',
    'for n in 1 2 3; do grep -c todo notes-$n; done', 'for f in docs/*.md; do echo "$f"; done', 'for f in docs/*.md; do node run.mjs "$f" 2>&1 | grep -c ok; done',
    'for f in src/*.js; do sed -i "s/a/b/" "$f"; done', 'for f in docs/*.md; do echo "$f"; done; grep -c todo "$f"',
    'rg -n "fn main" crates/x/src/lib.rs', "sed -n '/usePhysics/p' crates/x/src/lib.rs", 'sed -n 20,70p crates/x/src/lib.rs', 'tail -n 30 crates/x/src/lib.rs',
    'cat crates/x/src/lib.rs | head -40', 'tail -5 target/broker/finished.log',
  ].map((c) => bash(c));
  const replacement = [grep({ pattern: 'usePhysics', path: 'crates' })];

  // query-gate-grep-tool-glob.test.mjs
  const globs = [repo, other].flatMap((from) => ['target', 'src'].flatMap((dir) => [undefined, 't*.txt', 't{1,2}.txt', '*.cpp'].map(
    (glob) => grep({ pattern: 'passed|FAIL', output_mode: 'content', path: `${repo}/${dir}`, ...(glob ? { glob } : {}) }, { in: from }))));
  globs.push(grep({ pattern: 'passed|FAIL', path: scratch, glob: 't*.txt' }, { in: other }));

  // query-gate-outside-dir.test.mjs
  const outsideDir = [
    grep({ pattern: 'plan', path: scratch }), grep({ pattern: 'plan', path: `${scratch}/plans` }), grep({ pattern: 'plan', path: scratch, glob: '*.md', output_mode: 'content' }),
    grep({ pattern: 'plan', path: slashed(scratch) }), bash(`rg plan "${slashed(scratch)}"`), bash(`grep -rn plan "${slashed(scratch)}"`),
    grep({ pattern: 'plan', path: `${repo}/src` }), grep({ pattern: 'plan', path: repo }), grep({ pattern: 'plan', path: `${registered}/src` }),
    grep({ pattern: 'plan', path: registered }), grep({ pattern: 'plan', path: holder }), grep({ pattern: 'plan', path: `${repo}/..` }),
    grep({ pattern: 'plan' }), bash('rg plan "$SCRATCH/plans"'), bash(`rg plan "${slashed(scratch)}" src`), grep({ pattern: 'plan', path: `${other}/src` }),
    grep({ pattern: 'plan', path: `${scratch}/.ai` }), grep({ pattern: 'a', path: `${repo}/src/lib.rs` }), grep({ pattern: 'plan', path: `${scratch}/plans/a.md` }),
  ];

  // query-gate-variables.test.mjs
  const variables = [
    `S=${logTxt}; rg "^(Hamlet|Town|City):|^error" $S`, `S=${logTxt}; cargo test > $S 2>&1; rg "^error" $S; rg -v "overlap" $S | rg -A3 "^Town:"`,
    `S=${logTxt} && rg Town $S`, `cd ${slashed(repo)} && S=${logTxt} && rg Town $S`, `S=${logTxt}; rg Town \${S}`, `S=${logTxt}; rg Town "$S"`,
    `rg Town ${logBare}`, `S=${logBare}; rg Town $S`, `S=${logTxt}; grep -rn Town $S`, `S=${slashed(scratch)}; rg Town $S`,
    'FOO=1 rg fn crates/a/src/lib.rs', 'rg "fn main" $S', `S=${logTxt}; S=crates; rg Town $S`, `S=${slashed(`${repo}/crates`)}; rg fn $S`,
    `S=${logTxt}; rg Town $S crates/`, `S=${inOther}; rg x $S`, `S=$(echo ${logTxt}); rg Town $S`, `false && S=${logTxt}; rg Town "$S"`,
    `rg Town $S; S=${logTxt}`, `S=${logTxt} rg Town $S`, `(S=${logTxt}); rg Town $S`, `cd ${slashed(repo)} && S=${logTxt}; rg Town $S`,
    'S=; rg Town "$S"', 'FOO=1 rg fn crates/', 'FOO=1 BAR=2 grep -rn fn crates', 'env FOO=1 rg fn crates/', 'rg Town "$UNSET"',
    'D=.ai/tickets; grep -r x $D',
  ].map((c) => bash(c));
  const variablesOther = [ps(`$S = '${logTxt}'; rg Town $S`)];

  // git-search.test.mjs
  const git = [
    'git grep -n ModalOverlay -- src tests CMakeLists.txt | grep -v foo | head', 'git -C src grep -n ModalOverlay',
    'git -C "C:/Users/Chris Sparks/x" grep ModalOverlay', 'git --no-pager grep -n ModalOverlay', 'git -c color.ui=never grep ModalOverlay',
    'git grep ModalOverlay', 'grep -rn foo src CMakeLists.txt', 'rg -n foo src/ui CMakeLists.txt', 'rg -nA 3 foo src',
    'grep -rnC 2 foo src CMakeLists.txt', 'rg --max-columns 200 foo src', 'rg -nA 3 foo', 'git grep -n ModalOverlay -- src/a.cpp',
    'git -C . grep -n ModalOverlay -- src/a.cpp src/b.h', "git grep -n ModalOverlay -- 'src/*.cpp'", 'git log --grep=ModalOverlay',
    "rg -n -g '*.rs' foo crates/x/src/lib.rs", 'rg -nA 3 foo crates/x/src/lib.rs', 'grep -rnC 2 foo src/a.cpp', 'rg --max-columns 200 foo crates/x/src/lib.rs',
    'grep -rn foo src/a.cpp', 'grep -rn "foo bar" src/a.cpp',
    // A revision is named, so `git rev-parse` is asked.
    'git grep ModalOverlay HEAD', "git grep -n 'foo|bar' HEAD~0 -- src tests", 'git grep ModalOverlay HEAD -- src/a.cpp', 'git grep x nosuchrev src',
  ].map((c) => bash(c));

  // Shapes the gate reads in one branch only, and payloads that are not what the hook expects.
  const edges = [
    bash(''), { t: 'Bash', i: {} }, { t: 'Bash', i: { command: 0 } }, { t: 'Write', i: { file_path: 'a', content: 'grep -rn x src/' } },
    { t: 'Grep', i: {} }, grep({ pattern: 'x', path: 'src', glob: '*.py' }), grep({ pattern: 'x', type: 'py' }), grep({ pattern: 'a{2,1}', type: 'js' }),
    bash("rg -t js 'a{' src/"), bash("rg -t js '(a' src/"), bash("rg -t js '*a' src/"), bash("rg -t js 'a**' src/"), bash("rg -t js '[z-a]' src/"),
    bash("rg -t js '(?:a)+[b-d]{2,3}?' src/"), bash("grep -rn 'a|b' --include=*.js src"), bash("grep -rnE -w 'a|b' --include=*.js src"),
    bash('grep -rnw foo --include=*.js src'), bash('grep -rF "a.b" --include=*.rs src'), bash('grep -rl -A 2 -B3 foo -g "*.ts" src tests'),
    bash(`grep -rn ${'x'.repeat(130)} src/`), bash('Select-String -Path src/a.ts'), bash('sls -Pattern foo -Path a.ts,b.ts'),
    bash('grep -rn foo src/ lib/ app/ web/ api/ cli/'), bash('rg foo target/'), bash('rg -t py foo target/'), bash('grep -rn foo ../'),
    bash('grep -n foo a.ts | grep bar b.ts'), bash('xargs grep -rn foo'), bash('echo a | xargs -0 grep foo'), bash('tail target/t.txt -n 3'),
    bash("cat a.ts | select-string foo"), ps('Get-Content a.ts | Select-String -Pattern foo'), bash('cat a.ts | sed -n 3p'),
    bash('grep -rn foo src/ && echo done'), bash('cd /nowhere-at-all && grep -rn foo .'),
  ];

  // Harmless text of the shapes differences.json lists: no file is named.
  const harmless = ['cargo test 2>&1 | Select-String foo', 'Get-Process | Select-String -Pattern foo', 'Select-String foo'].map(ps);

  return [...harmless, ...main, ...mainOther, ...oneFile, ...oneFileOther, ...tool, ...toolOther, ...pipes, ...pipesOther, ...more, ...replacement,
    ...globs, ...outsideDir, ...variables, ...variablesOther, ...git, ...edges];
};

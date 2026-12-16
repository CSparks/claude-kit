// source-shell-gate-quoted-feed (KIT-T1999): a `<`, a `|` or an interpreter name inside quoted text that feeds nothing is no
// stdin feed. The quoted prose of a kit verb (`gate-strictness mark ... "<note>"`, `t notes`) and the inline program of a
// `python -c` / `node -e` that runs as its segment's own command, whose code cannot reach a shell, are read as text, so a `>`
// in them is no redirect. A real write still blocks: inline code that opens a source file for writing, code that reaches a
// shell, a pipe into a shell, a wrapper, a redirect after the quoted text. Run: node hooks/source-shell-gate-quoted-feed.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });

const MARK_NOTE = 'gate-strictness mark source-shell-write stopped "inline read-only python -c reading a jsonl row file; a > comparison inside the code was read as a write" 2>&1 | tail -3';
const ROWS_READ = String.raw`.venv/Scripts/python.exe -I -c "
import json,sys
n=0
for l in open(sys.argv[1],encoding='utf-8'):
    r=json.loads(l)
    if r['config']=='m9-priced' and r['kinds'].get('plan',0)>0:
        n+=1
        if n<3: print(json.dumps(r)[:900])
print(n,'files with plan chunks')
" results/general/I/part1/rows.jsonl`;
const TSV_READ = String.raw`.venv/Scripts/python.exe -I -c "
import csv,collections
r=list(csv.reader(open('results/general/linux/tests.tsv',encoding='utf-8'),delimiter='\t'))
print('short rows',[x for x in r[1:] if len(x)<7])
print(collections.Counter((x[3],x[6]) for x in r[1:] if len(x)>6))
for x in r[1:]:
    if len(x)>6 and x[5] not in ('0',''): print(x)"
q code "pack(" --path rust/pits-cli/tests/pack_cli.rs; q code "Windows" --path README.md`;

const TEXT = [
  ['the incident: a gate-strictness note naming python -c and a > sign, piped to tail', MARK_NOTE],
  ['the same note under t notes', MARK_NOTE.replace('gate-strictness mark source-shell-write stopped', 't notes KIT-T1')],
  ['a gate-strictness note naming an rm of a source file', 'gate-strictness mark source-shell-write stopped "an rm of src/a.rs was refused"'],
  ['the incident: read-only inline python with < and > comparisons and a file argument', ROWS_READ],
  ['the incident: read-only inline python reading a tsv, then q searches', TSV_READ],
  ['read-only inline python with comparisons beside a real pipe into tail', `python -I -c "import json; print(len([1]) > 6 or 1 < 2)" | tail -3`],
  ['read-only node -e with comparisons', `node -e "const n = 2; console.log(n < 3 && n > 1 || 0)"`],
];
for (const [name, command] of TEXT) check(`text, not a write: ${name}`, hits(command).length === 0);

const writes = (command, path) => hits(command).some((h) => h.path === path || h.ambiguous);
const WRITES = [
  ['inline python with < and > that opens a source file for writing', `python -I -c "n=0\nif n<3 and n>-1: open('src/a.py','w').write('x')"`, 'src/a.py'],
  ['the same write beside a real pipe into tail', `python -I -c "x = 1 < 2; open('src/a.py','w').write('x')" | tail -3`, 'src/a.py'],
  ['inline python that reaches a shell, with a comparison', `python -I -c "import os\nif 1<2: os.system('echo x > src/a.rs')"`, 'src/a.rs'],
  ['a note piped into a shell', `echo "python -c 1; echo x > src/a.rs" | sh`, 'src/a.rs'],
  ['a pipe into a shell running python', `cat x | sh -c "python - > src/a.rs"`, 'src/a.rs'],
  ['an interpreter behind a wrapper', `sudo python -c "n<3; open('src/a.py','w')"`, 'src/a.py'],
  ['a redirect after a kit note', `gate-strictness mark x stopped "python -c; a > b" > src/a.rs`, 'src/a.rs'],
  ['a redirect after inline code', `python -I -c "print(1<2)" > src/a.rs`, 'src/a.rs'],
  ['a redirect inside bash -c', `bash -c "cat x | python - > src/a.rs"`, 'src/a.rs'],
  ['code piped into python whose own code has a comparison', `cat code.txt | python -c "import sys; exec(sys.stdin.read()) if 1<2 else 0" && echo x > src/a.rs`, 'src/a.rs'],
];
for (const [name, command, path] of WRITES) check(`still a write: ${name}`, writes(command, path));

console.log(`\nsource-shell-gate-quoted-feed: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

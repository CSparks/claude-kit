// source-shell-gate-written-script (KIT-T1974): a script one command line writes (a quoted heredoc, tee, or the quoted words of a
// redirecting command) and then runs with an interpreter, a shell or by its own name does not exist when the hook runs, so its text
// is judged as code that will run: its file writes through codeHit, and as shell text unless every interpreter that runs it is proven
// inert. A write with no later run, a run of another file and an inert body stay clean. Run: node hooks/source-shell-gate-written-script.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const heredoc = (target, body) => `cat <<'EOF' > ${target}\n${body}\nEOF`;
const WRITE_PY = "open('src/o.rs', 'w').write('x')";
const WRITE_JS = "require('fs').writeFileSync('src/o.rs', 'x')";
const COPY = 'cp a.txt src/b.rs';
const INERT = "import json, re\nprint(json.dumps(re.findall('copy', 'copy rows')))";

const RUNS = [
  ['a python script that writes a file, run by python', `${heredoc('/tmp/t1974-x.py', WRITE_PY)}\npython /tmp/t1974-x.py`],
  ['the same run by python3 after a cd and a chain', `${heredoc('/tmp/t1974-x.py', WRITE_PY)}\ncd /tmp && python3 t1974-x.py`],
  ['a node script that writes a file, run by node', `${heredoc('/tmp/t1974-x.js', WRITE_JS)}\nnode /tmp/t1974-x.js`],
  ['a shell script that transfers a file, run by bash', `${heredoc('/tmp/t1974-x.sh', COPY)}\nbash /tmp/t1974-x.sh`],
  ['the same run by sh', `${heredoc('/tmp/t1974-x.sh', COPY)}\nsh /tmp/t1974-x.sh`],
  ['the same sourced', `${heredoc('/tmp/t1974-x.sh', COPY)}\nsource /tmp/t1974-x.sh`],
  ['the same run by its own name', `${heredoc('/tmp/t1974-x.sh', COPY)}\nchmod +x /tmp/t1974-x.sh && /tmp/t1974-x.sh`],
  ['a script written through tee', `tee /tmp/t1974-x.sh >/dev/null <<'EOF'\n${COPY}\nEOF\nbash /tmp/t1974-x.sh`],
  ['a script appended with a redirect', `cat <<'EOF' >> /tmp/t1974-x.sh\n${COPY}\nEOF\nbash /tmp/t1974-x.sh`],
  ['a path held in a variable', `F=/tmp/t1974-x.sh\n${heredoc('$F', COPY)}\nbash $F`],
  ['a script from echo with quoted words', `echo "${COPY}" > /tmp/t1974-x.sh; bash /tmp/t1974-x.sh`],
  ['python code from printf', `printf '%s' "${WRITE_PY}" > /tmp/t1974-x.py && python /tmp/t1974-x.py`],
  ['a script run by a wrapped shell', `${heredoc('/tmp/t1974-x.sh', COPY)}\nsudo bash /tmp/t1974-x.sh`],
  ['a script run inside a shell string', `${heredoc('/tmp/t1974-x.sh', COPY)}\nsh -c "bash /tmp/t1974-x.sh"`],
  ['an inline write that is shell-capable in a python body', `${heredoc('/tmp/t1974-x.py', "import os\nos.system('cp a.txt src/b.rs')")}\npython /tmp/t1974-x.py`],
];
for (const [name, command] of RUNS) check(`written then run is judged: ${name}`, hits(command).length > 0);

const CLEAN = [
  ['an inert python body run by python', `${heredoc('/tmp/t1974-x.py', INERT)}\npython /tmp/t1974-x.py`],
  ['a shell script written and never run', heredoc('/tmp/t1974-x.sh', COPY)],
  ['a python script written and only read back', `${heredoc('/tmp/t1974-x.py', WRITE_PY)}\ncat /tmp/t1974-x.py`],
  ['a script written and then listed and removed', `${heredoc('/tmp/t1974-x.sh', COPY)}\nls -l /tmp/t1974-x.sh && rm /tmp/t1974-x.sh`],
  ['another file run after the write', `${heredoc('/tmp/t1974-x.sh', COPY)}\nbash /tmp/t1974-other.sh`],
  ['a text note written and printed', `${heredoc('/tmp/t1974-notes.txt', 'copy rows')}\ncat /tmp/t1974-notes.txt`],
  ['an echoed note never run', 'echo "copy rows" > /tmp/t1974-notes.txt; wc -l /tmp/t1974-notes.txt'],
];
for (const [name, command] of CLEAN) check(`stays clean: ${name}`, hits(command).length === 0);

console.log(`\nsource-shell-gate-written-script: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

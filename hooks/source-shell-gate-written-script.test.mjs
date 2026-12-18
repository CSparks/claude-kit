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

const SHELL_BODY = heredoc('/tmp/t1976-x.sh', COPY);
const PY_BODY = heredoc('/tmp/t1976-x.py', WRITE_PY);
const NAMED = [
  ['a path written through a variable and run by its literal name', `F=/tmp/t1976-x.sh\n${heredoc('$F', COPY)}\nbash /tmp/t1976-x.sh`],
  ['a path written literally and run through a variable', `${SHELL_BODY}\nR=/tmp/t1976-x.sh; bash $R`],
  ['a path run through a variable no segment assigns', `${SHELL_BODY}\nbash $UNKNOWN`],
  ['a glob operand', `${SHELL_BODY}\nbash /tmp/t1976-*.sh`],
  ['a copy of the written file, run', `${SHELL_BODY}\ncp /tmp/t1976-x.sh /tmp/t1976-y.sh && bash /tmp/t1976-y.sh`],
  ['a move of the written file, run', `${SHELL_BODY}\nmv /tmp/t1976-x.sh /tmp/t1976-z.sh; sh /tmp/t1976-z.sh`],
  ['a pipeline that reads the file into python', `${PY_BODY}\ncat /tmp/t1976-x.py | python -`],
  ['a pipeline that reads the file into a shell', `${SHELL_BODY}\ncat /tmp/t1976-x.sh | bash`],
  ['an input redirect into python', `${PY_BODY}\npython - < /tmp/t1976-x.py`],
  ['an input redirect into a shell', `${SHELL_BODY}\nbash < /tmp/t1976-x.sh`],
  ['a run that also redirects its output to the path', `${SHELL_BODY}\nbash /tmp/t1976-x.sh >> /tmp/t1976-x.sh`],
  ['an arithmetic index on the line, beside a run', `${SHELL_BODY}\necho $[1 + 2]\nbash /tmp/t1976-x.sh`],
  ['a case statement on the line, beside a run', `case x in x) echo hi;; esac\n${SHELL_BODY}\nbash /tmp/t1976-x.sh`],
  ['a command substitution in an unquoted body', `cat <<EOF > /tmp/t1976-x.sh\n$(cp a.txt src/b.rs)\nEOF\nbash /tmp/t1976-x.sh`],
  ['a heredoc that cannot be read exactly, beside a run', `cat <<'EOF' > /tmp/t1976-x.sh\n${COPY}\nbash /tmp/t1976-x.sh`],
];
for (const [name, command] of NAMED) check(`written then run, names resolved: ${name}`, hits(command).length > 0);

const UNREAD = "cat <<'EOF'\nx = $[1]\nEOF";
const T1982 = [
  ['a quoted redirect script beside an unreadable heredoc', `echo "${COPY}" > /tmp/t1982-a.sh\n${UNREAD}\nbash /tmp/t1982-a.sh`],
  ['a quoted redirect script on a line the lexer cannot read, no heredoc', `echo "${COPY}" > /tmp/t1982-n.sh; echo $[1 + 2]; bash /tmp/t1982-n.sh`],
  ['a script run by an inert interpreter and then by a shell', `${heredoc('/tmp/t1982-b.sh', COPY)}\npython /tmp/t1982-b.sh\nbash /tmp/t1982-b.sh`],
  ['a copy onto a path another body already writes', `${heredoc('/tmp/t1982-c.sh', COPY)}\n${heredoc('/tmp/t1982-d.sh', 'echo hi')}\ncp /tmp/t1982-c.sh /tmp/t1982-d.sh && bash /tmp/t1982-d.sh`],
  ['a run by a bare relative name after a cd', `${heredoc('/tmp/t1982-e.sh', COPY)}\ncd /tmp && PATH=.:$PATH t1982-e.sh`],
  ['a run by a bare relative name', `${heredoc('t1982-f.sh', COPY)}\nPATH=.:$PATH t1982-f.sh`],
  ['a copy made by a redirect', `${heredoc('/tmp/t1982-g.sh', COPY)}\ncat /tmp/t1982-g.sh > /tmp/t1982-h.sh; bash /tmp/t1982-h.sh`],
  ['a copy made by a filter and a redirect', `${heredoc('/tmp/t1982-i.sh', COPY)}\nsed 's/x/y/' /tmp/t1982-i.sh > /tmp/t1982-j.sh; bash /tmp/t1982-j.sh`],
  ['a copy made through tee', `${heredoc('/tmp/t1982-k.sh', COPY)}\ncat /tmp/t1982-k.sh | tee /tmp/t1982-l.sh >/dev/null; bash /tmp/t1982-l.sh`],
  ['a copy made with a target directory option', `${heredoc('/tmp/t1982-m.sh', COPY)}\ncp -t /tmp/t1982-dir /tmp/t1982-m.sh && bash /tmp/t1982-dir/t1982-m.sh`],
];
for (const [name, command] of T1982) check(`written then run, closed: ${name}`, hits(command).length > 0);

const CLEAN = [
  ['a pipeline that reads the file and counts it', `${SHELL_BODY}\ncat /tmp/t1976-x.sh | wc -l`],
  ['a pipeline that reads the file into a search', `${PY_BODY}\ncat /tmp/t1976-x.py | grep import`],
  ['an unrelated interpreter call beside a harmless write', `${heredoc('/tmp/t1976-notes.txt', 'copy rows')}\npython -c "print(1)"`],
  ['an inert python body run by python', `${heredoc('/tmp/t1974-x.py', INERT)}\npython /tmp/t1974-x.py`],
  ['a shell script written and never run', heredoc('/tmp/t1974-x.sh', COPY)],
  ['a python script written and only read back', `${heredoc('/tmp/t1974-x.py', WRITE_PY)}\ncat /tmp/t1974-x.py`],
  ['a script written and then listed and removed', `${heredoc('/tmp/t1974-x.sh', COPY)}\nls -l /tmp/t1974-x.sh && rm /tmp/t1974-x.sh`],
  ['another file read after the write', `${heredoc('/tmp/t1974-x.sh', COPY)}\ncat /tmp/t1974-other.sh`],
  ['a text note written and printed', `${heredoc('/tmp/t1974-notes.txt', 'copy rows')}\ncat /tmp/t1974-notes.txt`],
  ['an echoed note never run', 'echo "copy rows" > /tmp/t1974-notes.txt; wc -l /tmp/t1974-notes.txt'],
];
for (const [name, command] of CLEAN) check(`stays clean: ${name}`, hits(command).length === 0);

console.log(`\nsource-shell-gate-written-script: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

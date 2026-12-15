// source-shell-gate-code-fed-closed (KIT-T1971, KIT-T1973): the code-fed path is closed by default. An interpreter word in a segment
// that a pipe, a heredoc or an input redirect feeds makes the whole text judged as code, in the directory of every segment when the
// feeds are not read exactly; a heredoc body is cut from the scanned line only when it is provenInert (an allowlist of modules
// and no reflection). Run: node hooks/source-shell-gate-code-fed-closed.test.mjs

import { provenInert } from './lib/inert-code-body.mjs';
import { scanAllShellWrites } from './lib/shell-write-scan.mjs';
import { substitutionBodies } from './lib/printer-substitutions.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const WRITE = "open('src/o.rs', 'w').write('x')";
const RUNS = "import os\nos.system('cp a.txt src/b.rs')";

const FEEDS = [
  ['a flag after the dash', `echo "${WRITE}" | python - arg`],
  ['a flag before the dash', `echo "${WRITE}" | python -u -`],
  ['a versioned interpreter', `echo "${WRITE}" | python3.12 -`],
  ['the py launcher', `echo "${WRITE}" | py -`],
  ['a closing paren after it', `(echo "${WRITE}" | python -)`],
  ['an output redirect after it', `echo "${WRITE}" | python - > target/out.txt`],
  ['a stderr redirect after it', `echo "${WRITE}" | python - 2>&1`],
  ['a chained command after it', `echo "${WRITE}" | python - && echo done`],
  ['a wrapper before it', `echo "${WRITE}" | sudo -u x python -`],
  ['a here-string', `python - <<< "${WRITE}"`],
  ['an input redirect from a here-string', `python < <(echo "${WRITE}")`],
  ['a py heredoc', `py - <<'EOF'\n${WRITE}\nEOF`],
  ['a heredoc after a flag', `python -u - <<'EOF'\n${WRITE}\nEOF`],
  ['a versioned heredoc', `python3.12 - <<'EOF'\n${WRITE}\nEOF`],
  ['a heredoc after another stdin redirect', `python - < /dev/null <<'EOF'\n${WRITE}\nEOF`],
  ['a loop that reads the pipe', `echo "${WRITE}" | while read l; do python -; done`],
  ['a shell string that runs it', `echo "${WRITE}" | sh -c "python -"`],
];
for (const [name, command] of FEEDS) check(`code fed to an interpreter is judged: ${name}`, hits(command).length > 0);

const SHELL = [
  ['os.system in piped quoted code', `echo "${RUNS}" | python - arg`],
  ['os.system in a py heredoc', `py - <<'EOF'\n${RUNS}\nEOF`],
  ['an import by name', "python - <<'EOF'\nfrom os import system\nsystem('cp a.txt src/b.rs')\nEOF"],
  ['an aliased os', "python - <<'EOF'\nimport os as o\no.system('cp a.txt src/b.rs')\nEOF"],
  ['pty', "python - <<'EOF'\nimport pty\npty.spawn(['cp', 'a.txt', 'src/b.rs'])\nEOF"],
  ['the os dict', "python - <<'EOF'\nimport os\nos.__dict__['system']('cp a.txt src/b.rs')\nEOF"],
  ['vars of os', "python - <<'EOF'\nimport os\nvars(os)['system']('cp a.txt src/b.rs')\nEOF"],
  ['a computed require', "node - <<'EOF'\nrequire('child' + '_process').execSync('cp a.txt src/b.rs')\nEOF"],
  ['a require through a variable', "node - <<'EOF'\nconst r = require;\nr('child_process').execSync('cp a.txt src/b.rs')\nEOF"],
];
for (const [name, command] of SHELL) check(`code that reaches a shell is judged: ${name}`, hits(command).length > 0);

const CLEAN = [
  ['a process search', 'ps aux | grep node'],
  ['a log search for py', 'git log | grep -i py'],
  ['a mention of shell calls ending in a search', 'echo "execSync( subprocess" > target/out.txt; ps aux | grep node'],
  ['piped plain code', 'echo "print(1)" | python -'],
  ['a heredoc with json and re', "python - <<'EOF'\nimport json, re\nprint(json.dumps({'copy': re.sub('a', 'b', 'copy rows')}))\nEOF"],
  ['a heredoc with os.path', "python - <<'EOF'\nimport os\nprint(os.path.join('a', 'copy'), os.getcwd())\nEOF"],
  ['a node heredoc with fs reads', "node - <<'EOF'\nconst fs = require('fs');\nconsole.log(fs.readFileSync('notes.md', 'utf8').length, 'copy rows');\nEOF"],
];
for (const [name, command] of CLEAN) check(`text, not a write: ${name}`, hits(command).length === 0);

const inert = (code, kind) => provenInert(code, kind);
check('inert: json and re', inert('import json, re\nprint(json.dumps(re.findall("a", "b")))', 'python'));
check('inert: os.path and os.getcwd', inert('import os\nprint(os.path.join("a"), os.getcwd())', 'python'));
check('inert: from os import path', inert('from os import path\nprint(path.sep)', 'python'));
check('not inert: subprocess', !inert('import subprocess', 'python'));
check('not inert: os.system', !inert('import os\nos.system("x")', 'python'));
check('not inert: an aliased os', !inert('import os as o\no.getcwd()', 'python'));
check('not inert: from os import system', !inert('from os import system', 'python'));
check('not inert: a dunder', !inert('print(().__class__)', 'python'));
check('not inert: getattr', !inert('import sys\ngetattr(sys, "x")', 'python'));
check('not inert: sys.modules', !inert('import sys\nsys.modules["os"]', 'python'));
check('inert: a literal require of fs', inert("const fs = require('fs');\nfs.readFileSync('a')", 'node'));
check('inert: a node: prefixed module', inert("require('node:path').join('a')", 'node'));
check('not inert: child_process', !inert("require('child_process')", 'node'));
check('not inert: a require through a variable', !inert('const r = require;\nr("x")', 'node'));
check('not inert: a dynamic import', !inert('import("x")', 'node'));
check('not inert: process.binding', !inert('process.binding("spawn_sync")', 'node'));
check('not inert: a computed member', !inert("this['con' + 'structor']", 'node'));

const noCallback = scanAllShellWrites(`echo "${RUNS}" | python -`, { hit: () => null, codeHit: () => null, shell: 'bash' });
check('no ambiguity callback: the trigger is still a blocking hit', noCallback.length === 1 && noCallback[0].ambiguous === true);
const nested = scanAllShellWrites(`echo $(echo "${RUNS}" | python -)`, { hit: () => null, codeHit: () => null, shell: 'bash', ambiguous: (a) => ({ path: 'AMBIGUOUS', ambiguity: a }) });
check('a nested scan inherits the ambiguity callback', nested.some((h) => h.path === 'AMBIGUOUS'));

check('a stray close brace does not balance an open parameter brace', substitutionBodies('echo "$(echo }${X:-)} ; cp a b)"').join('|') === 'echo }${X:-)} ; cp a b)"');
check('a heredoc inside a span runs it to the end', substitutionBodies('echo $(cat <<EOF\n)\ncp a b\nEOF\n)').join('|') === 'cat <<EOF\n)\ncp a b\nEOF\n)');

console.log(`\nsource-shell-gate-code-fed-closed: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

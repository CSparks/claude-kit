// source-shell-gate-inert-grammar (KIT-T1975): a body is cut from the scanned line only when an exact grammar proves it inert: ASCII
// text, no line continuation, whole-line imports of allowlisted modules, no reflection name, no bare attribute that runs a command,
// and for node no escape sequence, no computed member beyond a number or a plain string, no this or arguments. Interpreter names the
// lexer resolves (`p'y'thon`, `$PY`) are fed code too. Run: node hooks/source-shell-gate-inert-grammar.test.mjs

import { provenInert } from './lib/inert-code-body.mjs';
import { splitHeredocs } from './lib/heredoc-split.mjs';
import { substitutionBodies } from './lib/printer-substitutions.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const python = (code) => provenInert(code, 'python');
const node = (code) => provenInert(code, 'node');
const WRITE = "open('src/o.rs', 'w').write('x')";

const PYTHON_REFUSED = [
  ['a re-exported os through from', 'from pathlib import os\nos.system("x")'],
  ['a re-exported sys through from', 'from json import sys\nprint(sys.modules)'],
  ['a module outside the allowlist as a name', 'from shutil import subprocess'],
  ['a star import', 'from json import *'],
  ['a private name', 'from json import _default_encoder'],
  ['an os name outside the safe set', 'from os import system'],
  ['a module reached as an attribute', 'import json\njson.os.system("x")'],
  ['a bare attribute reference, not a call', 'import os\nrun = os.system'],
  ['a bare popen attribute', 'import json\nrun = json.popen'],
  ['a modules attribute', 'import sys\nsys.modules["os"]'],
  ['a line continuation hiding a dot', 'import os\nos.\\\nsystem("x")'],
  ['a full-width name', 'import os\nｏｓ.system("x")'],
  ['two imports on one line', 'import json; import subprocess'],
  ['a comma list with an unlisted module', 'import json, subprocess'],
  ['an import in a string', 'print("import data")'],
  ['an aliased os', 'import os as o\no.getcwd()'],
  ['a dunder', 'print(().__class__)'],
  ['getattr', 'import json\ngetattr(json, "x")'],
];
for (const [name, code] of PYTHON_REFUSED) check(`python not proven inert: ${name}`, !python(code));

const PYTHON_ACCEPTED = [
  ['json and re', "import json, re\nprint(json.dumps(re.findall('a', 'b')))"],
  ['os.path and os.getcwd', "import os\nprint(os.path.join('a', 'b'), os.getcwd())"],
  ['a from import of classes', 'from pathlib import Path\nfrom collections import Counter, defaultdict\nprint(Path(".").name)'],
  ['sys.argv and sys.stdout', 'import sys\nsys.stdout.write(sys.argv[0])'],
  ['an open for write', "open('a.txt', 'w').write('x')"],
  ['no imports', "print('copy rows')"],
];
for (const [name, code] of PYTHON_ACCEPTED) check(`python proven inert: ${name}`, python(code));

const NODE_REFUSED = [
  ['a unicode escape in a name', "proc\\u0065ss.binding('spawn_sync')"],
  ['a hex escape in a module name', "require('child\\x5fprocess')"],
  ['an octal escape', "const a = '\\101';"],
  ['a computed process member', "process['bind' + 'ing']('x')"],
  ['a variable member key', 'const a = [1]; const k = 0; console.log(a[k]);'],
  ['an optional computed member', 'const a = {}; console.log(a?.[k]);'],
  ['a template key', 'console.log(a[`x`]);'],
  ['a reflection call with a built key', "Object.getOwnPropertyDescriptor(Object.prototype, 'con' + 'structor')"],
  ['getPrototypeOf', 'Object.getPrototypeOf(async function () {})'],
  ['this', 'console.log(this);'],
  ['arguments', 'console.log(arguments[0]);'],
  ['a constructor reached through a call', '(() => 1).call().constructor'],
  ['a private member', 'process.stdout._handle'],
  ['a dynamic import', "import('x')"],
  ['an import in a string', "console.log('import data');"],
  ['a non-ASCII name', 'const ѕpawn = 1;'],
];
for (const [name, code] of NODE_REFUSED) check(`node not proven inert: ${name}`, !node(code));

const NODE_ACCEPTED = [
  ['a literal fs require', "const fs = require('fs');\nconsole.log(fs.readFileSync('a', 'utf8').length, 'copy rows');"],
  ['a node: prefixed require', "console.log(require('node:path').join('a', 'b'));"],
  ['a numeric index and a plain string key', "const o = { k: 1 }; console.log([1, 2][0], o['k']);"],
  ['a regex and a split on a newline', "console.log('a\\nb'.split('\\n'), /\\d+/.test('12'));"],
  ['process.argv', 'console.log(process.argv.length);'],
  ['an allowlisted import line', "import fs from 'node:fs';\nconsole.log(fs.existsSync('a'));"],
];
for (const [name, code] of NODE_ACCEPTED) check(`node proven inert: ${name}`, node(code));

const FEEDS = [
  ['a quoted interpreter name', `echo "${WRITE}" | p'y'thon -`],
  ['an escaped interpreter name', `echo "${WRITE}" | \\python -`],
  ['a variable interpreter name', `PY=python; echo "${WRITE}" | $PY -`],
  ['a substituted interpreter name', `echo "${WRITE}" | $(which python) -`],
  ['a quoted name after a heredoc-free redirect', `p'y'thon - < <(echo "${WRITE}")`],
];
for (const [name, command] of FEEDS) check(`fed code is judged: ${name}`, hits(command).length > 0);
check('piped code that calls system and holds a write word is judged', hits("echo \"system('cp a.txt src/b.rs')\" | python -").length > 0);
check('piped code with an inert text and no write word is clean', hits("echo \"print('copy rows')\" | python -").length === 0);

const mixed = splitHeredocs(`echo "python"; echo x | p'y'thon -`, { shell: 'bash' });
check('split: a mention in a string does not stand in for a fed interpreter', mixed && mixed.exact === false && mixed.codeAts.length === 1);
const placed = splitHeredocs("echo x | p'y'thon -", { shell: 'bash' });
check('split: a quoted interpreter name is recorded by position', placed && placed.exact && placed.codeAts.join() === '1');
const unread = splitHeredocs('echo x | $PY -', { shell: 'bash' });
check('split: a variable command word is unplaced and piped code', unread && unread.exact === false && unread.pipedCode);

const rest = (text) => substitutionBodies(text).join('|');
check('an escaped brace does not close a parameter', rest('echo "$(echo ${X:-\\}) ; cp a b)" ; cp c d') === 'echo ${X:-\\}) ; cp a b)" ; cp c d');
check('a quoted brace does not close a parameter', rest("echo $(echo ${X:-'})'} ; cp a b) ; cp c d") === "echo ${X:-'})'} ; cp a b) ; cp c d");
check('a plain balanced parameter still ends at the paren', rest('echo $(echo ${A}) ; cp c d') === 'echo ${A}');

console.log(`\nsource-shell-gate-inert-grammar: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

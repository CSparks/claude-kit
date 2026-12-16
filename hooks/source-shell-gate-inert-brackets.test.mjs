// source-shell-gate-inert-brackets (KIT-T1978): every bracket of a node or python body must hold a number, a plain string or a
// literal list, whatever precedes it; python frame and code attributes and built-string subscripts are refused; a heredoc line the
// splitter cannot read still routes to the code-fed scan when it names an interpreter; a mention in a body that is not cut makes the
// line inexact; a variable or substitution after a wrapper word is an unplaced command word. Run: node hooks/source-shell-gate-inert-brackets.test.mjs

import { provenInert } from './lib/inert-code-body.mjs';
import { feedsCode } from './lib/code-fed-hits.mjs';
import { INTERPRETER_MENTION, splitHeredocs } from './lib/heredoc-split.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const python = (code) => provenInert(code, 'python');
const node = (code) => provenInert(code, 'node');

const NODE_REFUSED = [
  ['a bracket after a comment', "const o = {}; o/**/['a' + 'b']"],
  ['a bracket after a call result', 'f()[k]'],
  ['a bracket after a keyword', 'return [k]'],
  ['a computed object key', 'const o = { [k]: 1 };'],
  ['a destructuring key', 'const { [k]: v } = o;'],
  ['a spread in an array', 'const a = [...xs];'],
  ['an array of names', 'const a = [x, y];'],
  ['a template-literal key', 'o?.[`a`]'],
  ['a bracket in a string', "console.log('[x]');"],
  ['a bracket in a regex', 'console.log(/[a-z]/.test(s));'],
];
for (const [name, code] of NODE_REFUSED) check(`node not proven inert: ${name}`, !node(code));

const NODE_ACCEPTED = [
  ['an index and a literal list', "console.log([1, 2, 3][0], ['a', 'b'].length);"],
  ['a nested literal list', 'console.log([[1, 2], [3]].length);'],
  ['a plain string key', "const o = { k: 1 }; console.log(o['k']);"],
];
for (const [name, code] of NODE_ACCEPTED) check(`node proven inert: ${name}`, node(code));

const PYTHON_REFUSED = [
  ['a generator frame', 'g = (x for x in [1])\nprint(g.gi_frame.f_back)'],
  ['a frame builtins read', 'print(f.f_builtins)'],
  ['a code object attribute', 'print(fn.gi_code)'],
  ['a traceback frame', 'print(e.tb_frame)'],
  ['a built-string subscript', "d = {}\nd['a' + 'b']"],
  ['a variable subscript', 'd = {}\nd[k]'],
  ['a comprehension', 'print([x for x in range(3)])'],
  ['a module that reaches the types module', 'import enum\nprint(enum.types.CodeType)'],
  ['an inspect module reached as an attribute', 'import dataclasses\nprint(dataclasses.inspect)'],
  ['a current frame call', 'import json\nprint(json.currentframe())'],
];
for (const [name, code] of PYTHON_REFUSED) check(`python not proven inert: ${name}`, !python(code));

const PYTHON_ACCEPTED = [
  ['an int index, a slice and a string key', "d = {'k': 1}\nprint(d['k'], 'abc'[1], 'abc'[:2], [1, 2][-1])"],
  ['sys.platform', 'import sys\nprint(sys.platform)'],
];
for (const [name, code] of PYTHON_ACCEPTED) check(`python proven inert: ${name}`, python(code));

const UNREADABLE = "p'y'thon - <<'EOF'\nprint(1)\nx = $[1]\nEOF";
check('an unreadable heredoc line that names a quoted interpreter routes to the code-fed scan', splitHeredocs(UNREADABLE, { shell: 'bash' }) === null && feedsCode(UNREADABLE, 'bash', UNREADABLE));
const PLAIN_UNREADABLE = "cat <<'EOF'\nx = $[1]\nEOF";
check('an unreadable heredoc line that names no interpreter stays on the normal scan', !feedsCode(PLAIN_UNREADABLE, 'bash', PLAIN_UNREADABLE));

const WRITE = "open('src/o.rs', 'w').write('x')";
const mentioned = splitHeredocs("cat <<'EOF' | bash\npython -\nEOF", { shell: 'bash' });
check('split: an interpreter mention in a body that is not cut makes the line inexact', mentioned && mentioned.exact === false);
const cutBody = splitHeredocs("python - <<'EOF'\nprint('python')\nEOF", { shell: 'bash' });
check('split: a mention in a body cut as inert stays exact', cutBody && cutBody.exact === true);
check('a shell-fed body that mentions python is judged', hits(`bash <<'EOF'\necho "${WRITE}" | python -\nEOF`).length > 0);

const specifier = splitHeredocs("cd /tmp/x && cat > a.mjs <<'EOF'\nimport fs from \"node:fs\";\nconst [a] = process.argv;\nEOF", { shell: 'bash' });
check('split: a node: module specifier in a written file body is not an interpreter mention', specifier && specifier.exact === true && !specifier.pipedCode);
check('a written file body with a node: specifier keeps its missing-folder context (no from)', hits("cd /tmp/x-missing && cat > a.mjs <<'EOF'\nimport fs from \"node:fs\";\nEOF").every((found) => !found.from));

const IMAGES = [
  ['a piped node image', `echo "${WRITE}" | docker run -i node:22`],
  ['a heredoc-fed python image', `docker run -i python:3 <<'EOF'\n${WRITE}\nEOF`],
  ['a podman python image with a registry path', `echo "${WRITE}" | podman run -i docker.io/library/python:3.12`],
  ['a nerdctl pypy image behind sudo', `echo "${WRITE}" | sudo nerdctl run --rm -i pypy:3`],
  ['a quoted node image', `echo "${WRITE}" | docker run -i 'node:alpine'`],
];
for (const [name, command] of IMAGES) check(`a container image is an interpreter feed: ${name}`, hits(command).length > 0);
const OPEN_IMAGES = [
  ['an image with a tag outside any list, behind sh -c', `echo "${WRITE}" | sh -c "docker run -i python:rc"`],
  ['a quoted node image on docker.exe', `echo "${WRITE}" | docker.exe run -i "node:iron"`],
  ['an image held in a variable', `IMG=node:iron; echo "${WRITE}" | docker run -i $IMG`],
  ['an image tag built from a variable', `T=iron; echo "${WRITE}" | docker run -i node:$T`],
  ['a quoted image that is not an import', `echo "${WRITE}" | docker run -i "node:fs"`],
];
for (const [name, command] of OPEN_IMAGES) check(`an image of any tag is an interpreter feed: ${name}`, hits(command).length > 0);
for (const text of ["import p from 'node:path';", 'const f = require("node:fs");', "const m = await import('node:test');", 'import {a} from "node:util"']) {
  check(`a node: specifier is no mention: ${text}`, !new RegExp(INTERPRETER_MENTION.source, 'i').test(text));
}
for (const text of ['x = "node:iron"', "echo 'python:rc'", 'docker run node:alpine', "img = 'node:path'", 'from python:rc']) {
  check(`outside an import, a mention stands: ${text}`, new RegExp(INTERPRETER_MENTION.source, 'i').test(text));
}
check('a node image feed is recorded as a fed interpreter by position', splitHeredocs('echo x | docker run -i node:22', { shell: 'bash' }).codeAts.join() === '1');
check('an image of another tool stays no interpreter', splitHeredocs('echo x | docker run -i redis:7', { shell: 'bash' }).exact === true);
check('a node: specifier in single quotes in a body is no mention', splitHeredocs("cat > a.mjs <<'EOF'\nimport p from 'node:path';\nEOF", { shell: 'bash' }).exact === true);

const wrapped = splitHeredocs('echo x | sudo $PY -', { shell: 'bash' });
check('split: a variable after a wrapper word is an unplaced command word', wrapped && wrapped.exact === false && wrapped.pipedCode);
const wrappedOpt = splitHeredocs('echo x | env -i `which python` -', { shell: 'bash' });
check('split: a substitution after a wrapper and its option is unplaced', wrappedOpt && wrappedOpt.exact === false);
const plainArg = splitHeredocs('echo x | grep "$A"', { shell: 'bash' });
check('split: a variable argument of a plain command stays placed', plainArg && plainArg.exact === true);
check('a wrapper-led variable interpreter feed that writes is judged', hits(`echo "${WRITE}" | sudo $PY -`).length > 0);

console.log(`\nsource-shell-gate-inert-brackets: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

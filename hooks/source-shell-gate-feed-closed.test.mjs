// source-shell-gate-feed-closed (KIT-T1984): an unreadable heredoc line that leads a segment with a substitution or a quoted expansion
// still routes to the code-fed scan; a variable after any known wrapper is an unplaced command word; python typing evaluators, string
// escapes beyond a small safe set and denied attribute names anywhere in the text keep a body from being proven inert.
// Run: node hooks/source-shell-gate-feed-closed.test.mjs

import { provenInert } from './lib/inert-code-body.mjs';
import { feedsCode } from './lib/code-fed-hits.mjs';
import { splitHeredocs } from './lib/heredoc-split.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const python = (code) => provenInert(code, 'python');
const WRITE = "open('src/o.rs', 'w').write('x')";

const UNREADABLE = (lead) => `${lead} - <<'EOF'\nx = $[1]\nEOF`;
const LEADS = [
  ['a command substitution lead', '$(echo $X)'],
  ['a backtick lead', '`echo $X`'],
  ['a plain variable lead', '$RUNNER'],
  ['a quoted variable lead', '"$RUNNER"'],
  ['a quoted braced lead', '"${RUNNER}"'],
  ['an ansi-c quoted lead', "$'run'"],
];
for (const [name, lead] of LEADS) {
  const line = UNREADABLE(lead);
  check(`an unreadable heredoc line with ${name} routes to the code-fed scan`, splitHeredocs(line, { shell: 'bash' }) === null && feedsCode(line, 'bash', line));
}
check('an unreadable heredoc line led by a plain command stays on the normal scan', !feedsCode("cat <<'EOF'\nx = $[1]\nEOF", 'bash', "cat <<'EOF'\nx = $[1]\nEOF"));

const WRAPPED = ['nsenter -t 1', 'uv run', 'ssh host', 'systemd-run --pipe', 'fakeroot', 'npx', 'sshpass -p x ssh host', 'wsl', 'bash -c', 'eval'];
for (const wrapper of WRAPPED) {
  const split = splitHeredocs(`echo x | ${wrapper} $RUNNER -`, { shell: 'bash' });
  check(`a variable after the wrapper ${wrapper} is an unplaced command word`, split && split.exact === false && split.pipedCode);
}
check('a wrapper-led variable feed that writes is judged', hits(`echo "${WRITE}" | nsenter -t 1 $RUNNER -`).length > 0);

const PYTHON_REFUSED = [
  ['a type-hint evaluator', 'import typing\nprint(typing.get_type_hints(f))'],
  ['a forward reference', 'from typing import ForwardRef\nprint(ForwardRef("x"))'],
  ['an evaluate call', 'print(ref.evaluate())'],
  ['a hex escape in a format field', "print('{0.\\x5f_class__}'.format(1))"],
  ['a unicode escape', "print('\\u005f')"],
  ['an octal escape', "print('\\137')"],
  ['a named escape', "print('\\N{LOW LINE}')"],
  ['a bare denied attribute name in a string', "print('{0.system}')"],
  ['a bare popen word', "x = 'popen'\nprint(x)"],
  ['a bare module name', 'print(subprocess)'],
  ['a bare types word', 'print(types)'],
];
for (const [name, code] of PYTHON_REFUSED) check(`python not proven inert: ${name}`, !python(code));

const PYTHON_ACCEPTED = [
  ['a regex with class escapes', "import re\nprint(re.findall('\\d+\\s*\\w', 'a1'))"],
  ['a newline and tab', "print('a\\n\\tb')"],
  ['sys.platform', 'import sys\nprint(sys.platform)'],
];
for (const [name, code] of PYTHON_ACCEPTED) check(`python proven inert: ${name}`, python(code));

console.log(`\nsource-shell-gate-feed-closed: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

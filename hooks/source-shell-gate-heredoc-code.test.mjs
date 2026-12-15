// source-shell-gate-heredoc-code (KIT-T1967, KIT-T1970): a command that feeds a heredoc or a pipe into node or python has its code
// judged by the code check and everything around it judged as any other command, bodies of other readers (bash, sh, ssh, sudo)
// included; an unquoted python body's substitutions are read; a quoted one is only code. A form the splitter does not read
// exactly (a shift, a backslash delimiter, no terminator) is judged whole. Run: node hooks/source-shell-gate-heredoc-code.test.mjs

import { splitHeredocs } from './lib/heredoc-split.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const lands = (command, path = 'src/b.rs') => hits(command).some((h) => h.path === path);

const QUOTED = "python - <<'EOF'\nfamilies = {'copy': 3}\nprint(families['copy'])\nprint('copy rows', families)\nEOF";
const TEXT = [
  ['a quoted heredoc printing a dict key copy and the string copy rows', QUOTED],
  ['the same behind a cd', `cd /d/dev/pits-compression && ${QUOTED}`],
  ['an unquoted heredoc holding copy text and no substitution', 'python - <<EOF\nprint("copy rows")\nEOF'],
  ['a quoted heredoc whose body holds a substitution that never runs', "python - <<'EOF'\nprint(\"$(cp a.txt src/b.rs)\")\nEOF"],
  ['a pipe of copy text into python', `echo "print('copy rows')" | python -`],
  ['a tab-indented terminator', "python - <<-'EOF'\n\tprint('copy rows')\n\tEOF"],
];
for (const [name, command] of TEXT) check(`text, not a write: ${name}`, hits(command).length === 0);

const WRITES = [
  ['a file transfer before the heredoc', `cp a.txt src/b.rs && ${QUOTED}`],
  ['a file transfer after the terminator', `${QUOTED}\ncp a.txt src/b.rs`],
  ['a file transfer between two heredocs', `${QUOTED}\ncp a.txt src/b.rs\n${QUOTED}`],
  ['a substitution in an unquoted heredoc body', 'python - <<EOF\nprint("$(cp a.txt src/b.rs)")\nEOF'],
  ['a backtick substitution in an unquoted heredoc body', 'python - <<EOF\nprint("`cp a.txt src/b.rs`")\nEOF'],
  ['a substitution after an apostrophe in an unquoted body', "python - <<EOF\nprint(it's $(cp a.txt src/b.rs))\nEOF"],
  ['a file transfer before a pipe into python', 'cp a.txt src/b.rs; echo x | python -'],
  ['a substitution in the text piped into python', 'echo $(cp a.txt src/b.rs) | python -'],
];
for (const [name, command] of WRITES) check(`still a write: ${name}`, lands(command));
check('a redirect on the opener line names its target', lands("python - <<'EOF' > src/a.rs\nprint(1)\nEOF", 'src/a.rs'));
check('code in the body that writes a file is still judged', lands("python - <<'EOF'\nopen('src/a.rs', 'w').write('x')\nEOF", 'src/a.rs'));
check('an unterminated heredoc is judged as a whole, not trusted', hits("cp a.txt src/b.rs; python - <<'EOF'\nprint(1)").length > 0);

const OPAQUE = [
  ['a shift inside $(( ))', 'echo $((1 << 2)); cp a.txt src/b.rs'],
  ['a shift inside (( ))', '((x = 1 << 2)); cp a.txt src/b.rs'],
  ['a shift inside $[ ]', 'echo $[1 << 2]; cp a.txt src/b.rs'],
  ['an escaped quote before a << in a double-quoted string', 'echo "a\\" <<EOF"; cp a.txt src/b.rs'],
];
for (const [name, command] of OPAQUE) check(`not an opener: ${name}`, lands(command));
const MIXED = [
  ['a bash heredoc beside a python heredoc', "bash <<EOF\ncp a.txt src/b.rs\nEOF\npython - <<'EOF2'\nprint('copy rows')\nEOF2"],
  ['an sh heredoc beside a python heredoc', "python - <<'EOF2'\nprint(1)\nEOF2\nsh <<EOF\ncp a.txt src/b.rs\nEOF"],
  ['a bash heredoc on the same line as a python one', "python - <<'A' && bash <<B\nprint(1)\nA\ncp a.txt src/b.rs\nB"],
  ['an ssh heredoc', "ssh host <<EOF\ncp a.txt src/b.rs\nEOF\npython - <<'EOF2'\nprint(1)\nEOF2"],
  ['a sudo wrapped shell heredoc', "sudo bash <<EOF\ncp a.txt src/b.rs\nEOF\npython - <<'EOF2'\nprint(1)\nEOF2"],
];
for (const [name, command] of MIXED) check(`every other body is scanned: ${name}`, lands(command));
check('a concatenated quoted delimiter keeps the body literal', hits("python - <<E\"O\"F\nprint('$(cp a.txt src/b.rs)')\nEOF").length === 0);
check('a backslash in the delimiter is not trusted', lands('cp a.txt src/b.rs && python - <<\\EOF\nprint(1)\nEOF'));
check('a carriage return on the terminator line is not trusted', lands("cp a.txt src/b.rs\npython - <<'EOF'\nprint(1)\nEOF\r\n"));

const split = (command) => splitHeredocs(command, { shell: 'bash' });
const cut = split("python - <<'EOF'\none\nEOF\nrest");
check('split: a quoted python body is cut, the line keeps its opener and what follows', cut && cut.bare === "python - <<'EOF'\nrest" && cut.expanded.length === 0 && cut.codeAts.join() === '0');
const open = split('x\npython - <<EOF\n$(two)\nEOF');
check('split: an unquoted python body is kept for its substitutions, with its segment index', open && open.expanded.length === 1 && open.expanded[0].text === '$(two)\n' && open.expanded[0].at === 1);
const shellBody = split("bash <<EOF\ncp a b\nEOF\npython - <<'EOF'\nx\nEOF");
check('split: a bash body stays in the line', shellBody && shellBody.bare === "bash <<EOF\ncp a b\nEOF\npython - <<'EOF'\n");
check('split: a << inside quotes or a comment or <<< opens nothing', split("echo '<<EOF' \"<<EOF\" <<<x # <<EOF").bare === "echo '<<EOF' \"<<EOF\" <<<x # <<EOF");
const NOT_EXACT = [
  ['no terminator', 'python - <<EOF\nbody'],
  ['a shift in $[ ]', 'echo $[1<<2]\npython - <<EOF\nx\nEOF'],
  ['a backslash delimiter', 'python - <<\\EOF\nx\nEOF'],
  ['an unclosed quote', "echo 'a\npython - <<EOF\nx\nEOF"],
  ['a heredoc inside a group', '(python - <<EOF\nx\nEOF\n)'],
];
for (const [name, command] of NOT_EXACT) check(`split: null for ${name}`, split(command) === null);

const CAPABLE = [
  ['os.system in a python body', "python - <<'EOF'\nimport os\nos.system('cp a.txt src/b.rs')\nEOF"],
  ['subprocess with a list in a python body', "python - <<'EOF'\nimport subprocess\nsubprocess.run(['cp', 'a.txt', 'src/b.rs'])\nEOF"],
  ['subprocess with a shell string in a python body', "python - <<'EOF'\nimport subprocess\nsubprocess.run('cp a.txt src/b.rs', shell=True)\nEOF"],
  ['child_process in a node body', "node - <<'EOF'\nrequire('child_process').execSync('cp a.txt src/b.rs')\nEOF"],
  ['os.system in an unquoted python body', 'python - <<EOF\nimport os\nos.system("cp a.txt src/b.rs")\nEOF'],
];
for (const [name, command] of CAPABLE) check(`shell-capable body is judged as shell text: ${name}`, hits(command).length > 0);
const capable = split(CAPABLE[0][1]);
check('split: a shell-capable body stays in the line, its interpreter still recorded', capable && capable.bare === CAPABLE[0][1] && capable.expanded.length === 0 && capable.codeAts.join() === '0');
check('split: a body that cannot reach a shell is still cut', split("python - <<'EOF'\nimport os\nprint(os.getcwd())\nEOF").bare === "python - <<'EOF'\n");

const QUOTED_SUBSTITUTIONS = [
  ['a paren inside single quotes in the span', 'python - <<EOF\nprint("$(printf %s \')\' ; cp a.txt src/b.rs)")\nEOF'],
  ['a paren inside double quotes in the span', 'python - <<EOF\nprint("$(echo ")" ; cp a.txt src/b.rs)")\nEOF'],
  ['a quoted operand in the span', 'python - <<EOF\nprint("$(cp \'a.txt\' \'src/b.rs\')")\nEOF'],
  ['an apostrophe before the span and a quote after', "python - <<EOF\nprint(it's $(cp a.txt src/b.rs) 'x')\nEOF"],
];
for (const [name, command] of QUOTED_SUBSTITUTIONS) check(`unquoted body substitution keeps its own quotes: ${name}`, lands(command));
check('a quoted heredoc body holding the same span is only text', hits('python - <<\'EOF\'\nprint("$(printf %s \')\' ; cp a.txt src/b.rs)")\nEOF').length === 0);

check('a leader a segment assigns is read inside the body substitution', lands('C=cp; python - <<EOF\nprint("$($C a.txt src/b.rs)")\nEOF'));
check('a variable the line assigns is no free path in the body substitution', hits('X=src/b.rs; python - <<EOF\nprint("$(cp a.txt $X)")\nEOF').length > 0);

const UNREAD = [
  ['a case clause in an unquoted body span', 'python - <<EOF\nprint("$(case x in x) cp a.txt src/b.rs;; esac)")\nEOF'],
  ['a comment in an unquoted body span', 'python - <<EOF\nprint("$(echo # )\ncp a.txt src/b.rs)")\nEOF'],
  ['a case clause in a printed substitution', 'echo "$(case x in x) cp a.txt src/b.rs;; esac)"'],
  ['a comment in a printed substitution', 'echo "$(echo # )\ncp a.txt src/b.rs)"'],
  ['a closing brace parameter holding a paren in a printed substitution', 'echo "$(echo ${X:-)} ; cp a.txt src/b.rs)"'],
];
for (const [name, command] of UNREAD) check(`a span the reader cannot close is read to the end: ${name}`, hits(command).length > 0);
check('a hash inside a word of a body span is no comment', hits('python - <<EOF\nprint("$(echo a#b)")\nEOF').length === 0);
check('balanced braces in a body span end it at the paren', hits('python - <<EOF\nprint("$(echo ${HOME})")\nEOF').length === 0);

const PIPED_DATA = [
  ['quoted code that runs a shell piped into python', 'echo "import os; os.system(\'cp a.txt src/b.rs\')" | python -'],
  ['the same into a wrapped python', 'echo "import os; os.system(\'cp a.txt src/b.rs\')" | sudo python -'],
];
for (const [name, command] of PIPED_DATA) check(`piped code that reaches a shell is judged as shell text: ${name}`, hits(command).length > 0);
check('piped code that reaches a shell and holds no write word is clean', hits('echo "import os; os.system(\'ls\')" | python -').length === 0);
check('piped plain code is clean', hits('echo "print(1)" | python -').length === 0);

const pipes = split('cd a | python -\nx');
check('split: a pipe-fed interpreter is recorded with its segment index', pipes && pipes.codeAts.join() === '1' && pipes.exact);
check('split: a heredoc and a pipe both record theirs', split("python - <<'E'\nx\nE\necho y | node -").codeAts.join() === '0,4');
const wrapped = split('echo y | sudo python -');
check('split: an interpreter word a wrapper leads is recorded too', wrapped.exact && wrapped.codeAts.join() === '1');
check('split: an interpreter mention outside every fed segment makes the indexes inexact', split('echo y | sh -c "python -"').exact === false);
check('split: an interpreter in a loop that reads the pipe makes the indexes inexact', split('echo y | while read l; do python -; done').exact === false);

console.log(`\nsource-shell-gate-heredoc-code: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

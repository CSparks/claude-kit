// source-shell-gate-heredoc-code (KIT-T1967): a command that feeds a heredoc or a pipe into an interpreter has its code judged by
// the code check and every other command around it judged as any other (a file transfer before or after the heredoc, a redirect
// on the opener line); the substitutions an unquoted heredoc body runs are read; a quoted heredoc body is only code, so the word
// copy inside it stays text. Run: node hooks/source-shell-gate-heredoc-code.test.mjs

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

const split = splitHeredocs("cat <<'A' <<B\none\nA\n$(two)\nB\nrest");
check('split: two heredocs on one line give their bodies in order', split && split.bodies.map((b) => b.text).join('|') === 'one\n|$(two)\n');
check('split: only the unquoted delimiter expands', split && split.bodies.map((b) => b.expands).join() === 'false,true');
check('split: the line keeps its openers and what follows the terminators', split && split.bare === "cat <<'A' <<B\nrest");
check('split: a << inside quotes or a comment or <<< opens nothing', splitHeredocs("echo '<<EOF' \"<<EOF\" <<<x # <<EOF").bodies.length === 0);
check('split: no terminator is null', splitHeredocs('cat <<EOF\nbody') === null);

console.log(`\nsource-shell-gate-heredoc-code: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

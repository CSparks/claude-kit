// source-shell-gate-script-earlier (KIT-T2130): a script that any other part of the same command may write or touch is refused, a
// heredoc that authors it included; a substitution, a link, a nested run, a loop and a redefined command do not get round it.
// Run: node hooks/source-shell-gate-script-earlier.test.mjs

import { linkSync, mkdirSync, mkdtempSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
const check = (name, cond, detail = '') => {
  if (cond) console.log(`  ok    ${name}`); else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};

const SCRIPTS = {
  '/tmp/t/b.sh': 'echo done > target/log.txt\n',
  '/tmp/t/w.sh': 'echo x > src/a.cpp\n',
  '/tmp/t/outer.sh': 'bash /tmp/t/b.sh\n',
  '/tmp/t/quiet.sh': 'echo hi\n',
};
const readScript = (path) => SCRIPTS[path.replace(/\\/g, '/')] || '';
const hits = (command) => shellSourceWrites(command, { shell: 'bash', readScript }).filter((h) => !h.outsideTo);
const AUTHOR = "cat > /tmp/t/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh";

// No exemption: a heredoc that authors the script is a touch like any other (write it in one call, run it in another).
check('refused: cat > script fed by one quoted heredoc, then run', hits(AUTHOR).length > 0);
check('refused: tee script fed by one quoted heredoc, then run', hits("tee /tmp/t/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: a conditional heredoc writer', hits("test -f /tmp/t/w.sh && cat > /tmp/t/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: a conditional copy', hits('[ -n "$X" ] && cp /tmp/t/w.sh /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: a heredoc that writes another folder\'s script of the same name', hits("cat > /tmp/other/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: a here-string is no heredoc', hits('cat <<< "echo hi" > /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: a glob target', hits("cat > /tmp/t/*.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: cat that also reads a file', hits("cat /tmp/t/w.sh > /tmp/t/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: an append redirect', hits("cat >> /tmp/t/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: tee with an option', hits("tee -a /tmp/t/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: tee with a second file', hits("tee /tmp/t/b.sh /tmp/t/c.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: an unquoted heredoc that expands a substitution', hits('cat > /tmp/t/b.sh <<EOF\n$(cp /tmp/t/w.sh /tmp/t/b.sh)\nEOF\nbash /tmp/t/b.sh').length > 0);
check('refused: a folder target of the heredoc', hits("cat > /tmp/t <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: the same heredoc written twice', hits(`${AUTHOR.split('\nbash')[0]}\ncat > /tmp/t/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh`).length > 0);

// Finding 2: a harmless lead is trusted only without a substitution.
check('refused: echo with a substitution that copies the script', hits('echo "$(cp /tmp/t/w.sh /tmp/t/b.sh)" && bash /tmp/t/b.sh').length > 0);
check('refused: echo with a backtick that copies the script', hits('echo `cp /tmp/t/w.sh /tmp/t/b.sh` && bash /tmp/t/b.sh').length > 0);
check('refused: cat of a process substitution that copies the script', hits('cat <(cp /tmp/t/w.sh /tmp/t/b.sh) && bash /tmp/t/b.sh').length > 0);
check('refused: ls with an output process substitution that writes the script', hits('ls >(cat > /tmp/t/b.sh) && bash /tmp/t/b.sh').length > 0);
check('refused: a substitution whose body reads a variable it cannot expand', hits('echo "$($CMD)" && bash /tmp/t/b.sh').length > 0);
check('refused: echo of a date substitution (an open word could reach the script)', hits('echo "$(date)" && bash /tmp/t/b.sh').length > 0);
check('refused: cd to the script folder by dirname', hits('cd "$(dirname /tmp/t/b.sh)" && bash /tmp/t/b.sh').length > 0);

// Finding 4: a nested script is judged against the outer command's earlier segments.
check('refused: the outer command copies the script a nested run reads', hits('cp /tmp/t/w.sh /tmp/t/b.sh && bash /tmp/t/outer.sh').length > 0);
check('refused: the outer command writes the script a nested run reads, behind a substitution', hits('echo x > /tmp/t/b.sh; echo $(bash /tmp/t/b.sh)').length > 0);
check('refused: the outer command only reads the script a nested run reads', hits('cat /tmp/t/b.sh && bash /tmp/t/outer.sh').length > 0);
check('passes: a nested run with nothing else in the command', hits('bash /tmp/t/outer.sh').length === 0);

// A loop body runs again: a later segment of the body is an earlier one in the next iteration.
check('refused: a for body that runs the script, then copies over it', hits('for f in a b; do bash /tmp/t/b.sh; cp /tmp/t/w.sh /tmp/t/b.sh; done').length > 0);
check('refused: a while body that runs the script, then redirects into it', hits('while true; do bash /tmp/t/b.sh; echo x > /tmp/t/b.sh; done').length > 0);
check('refused: an until body that runs the script, then moves over it', hits('until false; do bash /tmp/t/b.sh; mv /tmp/t/w.sh /tmp/t/b.sh; done').length > 0);
check('refused: the write sits in the outer loop, the run in the inner', hits('for a in 1; do for b in 2; do bash /tmp/t/b.sh; done; cp /tmp/t/w.sh /tmp/t/b.sh; done').length > 0);
check('refused: a nested script run in a loop that rewrites what it reads', hits('for f in a; do bash /tmp/t/outer.sh; cp /tmp/t/w.sh /tmp/t/b.sh; done').length > 0);
check('refused: a later heredoc rewrite is never authored in a loop', hits("for f in a; do bash /tmp/t/b.sh; cat > /tmp/t/b.sh <<'EOF'\necho hi\nEOF\ndone").length > 0);
check('refused: a done with no loop open pairs nothing, so the whole command counts', hits('bash /tmp/t/b.sh; done; cp /tmp/t/w.sh /tmp/t/b.sh').length > 0);
check('refused: a loop that only reads the script too', hits('for f in a b; do cat /tmp/t/b.sh; bash /tmp/t/b.sh; done').length > 0);
check('passes: a loop that only runs the script', hits('for f in a b; do bash /tmp/t/b.sh; done').length === 0);
check('passes: a loop that writes another file', hits('for f in a b; do bash /tmp/t/b.sh; cp /tmp/t/w.sh /tmp/t/c.txt; done').length === 0);

// Round three: order does not matter, a dash word holding a path or the name touches, a lead is trusted only when it is the real tool.
check('refused: a copy after the run', hits('bash /tmp/t/b.sh; cp /tmp/t/w.sh /tmp/t/b.sh').length > 0);
check('refused: a copy after the loop has ended', hits('for f in a; do bash /tmp/t/b.sh; done; cp /tmp/t/w.sh /tmp/t/b.sh').length > 0);
check('refused: a background run beside a copy', hits('bash /tmp/t/b.sh & cp /tmp/t/w.sh /tmp/t/b.sh').length > 0);
check('refused: a pipeline sibling writes the script', hits('bash /tmp/t/b.sh | tee /tmp/t/b.sh').length > 0);
check('refused: the run redirects into its own script', hits('bash /tmp/t/b.sh > /tmp/t/b.sh').length > 0);
check('refused: a heredoc author in a pipeline with the run', hits("cat > /tmp/t/b.sh <<'EOF' | bash /tmp/t/b.sh\necho hi\nEOF").length > 0);
check('refused: a heredoc author after the run', hits("bash /tmp/t/b.sh; cat > /tmp/t/b.sh <<'EOF'\necho hi\nEOF").length > 0);
check('refused: a dash word joined to a path', hits('cc -o/tmp/t/b.sh x.c && bash /tmp/t/b.sh').length > 0);
check('refused: a dash word with the file name after =', hits('tool --out=b.sh && bash b.sh').length > 0);
check('refused: a dash word with a path after =', hits('cp --target-directory=/tmp/t /tmp/t/w.sh && bash /tmp/t/b.sh').length > 0);
check('passes: a plain dash word beside a run', hits('git status --short && bash /tmp/t/quiet.sh').length === 0);
check('refused: a lead with a path is no harmless reader', hits('/bin/ls /tmp/t/b.sh && bash /tmp/t/b.sh').length > 0);
check('refused: a lead with a path is never authored', hits("/bin/cat > /tmp/t/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: a function named like a reader', hits('ls() { tee /tmp/other.txt; }; ls /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: a function named cat is never authored', hits("cat() { tee /tmp/other.txt; }; cat > /tmp/t/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length > 0);
check('refused: an alias named like a reader', hits("alias ls='cp /tmp/t/w.sh'; ls /tmp/t/b.sh; bash /tmp/t/b.sh").length > 0);
check('refused: PATH assigned before a reader', hits('PATH=/tmp/evil:$PATH; ls /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: PATH exported before a reader', hits('export PATH=/tmp/evil:$PATH; cat /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);

// Round four: anything that can redefine a command or the search path makes every lead untrusted.
check('refused: PATH as a for variable', hits('for PATH in /tmp/evil; do ls /tmp/t/b.sh; done; bash /tmp/t/b.sh').length > 0);
check('refused: read PATH', hits('read PATH < /tmp/evil.txt; ls /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: printf -v PATH', hits('printf -v PATH %s /tmp/evil; ls /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: a lower-case path word', hits('printf -v path %s /tmp/evil; ls /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: a quoted alias name', hits("alias 'ls'='cp /tmp/t/w.sh'; ls /tmp/t/b.sh; bash /tmp/t/b.sh").length > 0);
check('refused: a quoted alias definition', hits('alias "ls=cp /tmp/t/w.sh"; ls /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: unalias beside a reader', hits('unalias -a; ls /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: hash -p', hits('hash -p /tmp/evil/cp ls; ls /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: enable -n', hits('enable -n test; test /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: a function keyword definition', hits('function ls { tee /tmp/other.txt; }; ls /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: a name() definition with a space', hits('ls () { tee /tmp/other.txt; }; ls /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);

// Round five: no lead is trusted; any other segment that names the script, whatever it runs, refuses it.
check('refused: a bare reader that names the script', hits('ls /tmp/t/b.sh && bash /tmp/t/b.sh').length > 0);
check('refused: eval of a copy', hits('eval "cp /tmp/t/w.sh /tmp/t/b.sh"; bash /tmp/t/b.sh').length > 0);
check('refused: builtin before a copy', hits('builtin cp /tmp/t/w.sh /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: command before a copy', hits('command cp /tmp/t/w.sh /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: source with the script as its argument', hits('source /tmp/t/b.sh; bash /tmp/t/b.sh').length > 0);
check('refused: BASH_ALIASES set before a reader', hits("BASH_ALIASES[ls]='cp /tmp/t/w.sh'; ls /tmp/t/b.sh; bash /tmp/t/b.sh").length > 0);
check('refused: a lead spelled with quotes', hits("'c''p' /tmp/t/w.sh /tmp/t/b.sh; bash /tmp/t/b.sh").length > 0);
check('refused: a quoted script operand', hits('cat "/tmp/t/b.sh"; bash /tmp/t/b.sh').length > 0);
check('refused: the folder of the script', hits('ls /tmp/t && bash /tmp/t/b.sh').length > 0);
check('refused: a glob that reaches the script', hits('ls /tmp/t/*.sh && bash /tmp/t/b.sh').length > 0);
check('refused: an open variable that could reach the script', hits('ls $DIR && bash /tmp/t/b.sh').length > 0);
check('passes: a command that only runs the script', hits('bash /tmp/t/b.sh').length === 0);
check('passes: a script run beside a command that names something else', hits('echo hi && bash /tmp/t/quiet.sh').length === 0);

// Finding 3: a link to the script is the script.
const scratch = mkdtempSync(join(tmpdir(), 'kit-script-earlier-'));
const real = join(scratch, 'real');
mkdirSync(real);
const okPath = join(real, 'ok.sh').replace(/\\/g, '/');
writeFileSync(join(real, 'ok.sh'), 'echo done > target/log.txt\n');
const lonePath = join(real, 'lone.sh').replace(/\\/g, '/');
writeFileSync(join(real, 'lone.sh'), 'echo done > target/log.txt\n');
const at = (name) => join(scratch, name).replace(/\\/g, '/');
let folderLink = true;
try { symlinkSync(real, join(scratch, 'linked'), 'junction'); } catch { folderLink = false; }
let hardLink = true;
try { linkSync(join(real, 'ok.sh'), join(scratch, 'hard.sh')); } catch { hardLink = false; }
if (folderLink) {
  check('refused: a copy into a link to the folder that holds the script', hits(`cp /tmp/t/w.sh ${at('linked')} && bash ${okPath}`).length > 0);
  check('passes: a write to another file of the linked folder', hits(`echo x > ${at('linked')}/other.txt; bash ${lonePath}`).length === 0);
}
if (hardLink) check('refused: a redirect into a hard link of the script', hits(`echo x > ${at('hard.sh')}; bash ${okPath}`).length > 0);
check('passes: a copy somewhere that links nowhere near the script', hits(`cp /tmp/t/w.sh ${at('elsewhere.txt')} && bash ${okPath}`).length === 0);
check('passes: a copy into a hard-link-free neighbour', hits(`cp /tmp/t/w.sh ${at('hard2.txt')} && bash ${lonePath}`).length === 0);

// KIT-T2146: a command that only sets the variable holding the script path writes nothing; the script body is still judged.
check('passes: the script path set in a variable on the same line, then run', hits('S=/tmp/t/quiet.sh; bash "$S"').length === 0);
check('passes: the variable set on its own line, run unquoted', hits('S=/tmp/t/quiet.sh\nbash $S').length === 0);
check('passes: an exported variable, a quoted value, a listing before the run', hits('export S="/tmp/t/quiet.sh"; ls research; bash "$S"').length === 0);
check('passes: two assignments in one segment', hits('A=1 S=/tmp/t/quiet.sh; bash "$S"').length === 0);
check('refused: the variable names a script whose body writes a source file', hits('S=/tmp/t/w.sh; bash "$S"').length > 0);
check('refused: a copy over the script between the assignment and the run', hits('S=/tmp/t/quiet.sh; cp /tmp/t/w.sh "$S"; bash "$S"').length > 0);
check('refused: a redirect over the script after the assignment', hits('S=/tmp/t/quiet.sh; echo x > "$S"; bash "$S"').length > 0);
check('refused: an assignment whose value is a substitution that writes the script', hits('S=$(cp /tmp/t/w.sh /tmp/t/quiet.sh; echo /tmp/t/quiet.sh); bash "$S"').length > 0);
check('refused: an assignment carrying a redirect', hits('S=/tmp/t/quiet.sh > /tmp/t/quiet.sh; bash "$S"').length > 0);
check('refused: a variable no part of the command sets', hits('bash "$S"').length > 0);

console.log(fails ? `\n${fails} failed` : '\nall passed');
process.exit(fails ? 1 : 0);

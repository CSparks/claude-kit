// source-shell-gate-script-earlier (KIT-T2130): a script that an earlier part of the same command may write is refused, and the one
// exemption (a heredoc-fed `cat > script` or `tee script`) is exact; a substitution, a link and a nested run do not get round it.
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

// Finding 1: the authored exemption is exact.
check('passes: cat > script fed by one quoted heredoc, then run', hits(AUTHOR).length === 0);
check('passes: tee script fed by one quoted heredoc, then run', hits("tee /tmp/t/b.sh <<'EOF'\necho hi\nEOF\nbash /tmp/t/b.sh").length === 0);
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
check('passes: echo of a date substitution', hits('echo "$(date)" && bash /tmp/t/b.sh').length === 0);
check('passes: cd to the script folder by dirname', hits('cd "$(dirname /tmp/t/b.sh)" && bash /tmp/t/b.sh').length === 0);

// Finding 4: a nested script is judged against the outer command's earlier segments.
check('refused: the outer command copies the script a nested run reads', hits('cp /tmp/t/w.sh /tmp/t/b.sh && bash /tmp/t/outer.sh').length > 0);
check('refused: the outer command writes the script a nested run reads, behind a substitution', hits('echo x > /tmp/t/b.sh; echo $(bash /tmp/t/b.sh)').length > 0);
check('passes: the outer command only reads the script a nested run reads', hits('cat /tmp/t/b.sh && bash /tmp/t/outer.sh').length === 0);
check('passes: a nested run with nothing earlier', hits('bash /tmp/t/outer.sh').length === 0);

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

console.log(fails ? `\n${fails} failed` : '\nall passed');
process.exit(fails ? 1 : 0);

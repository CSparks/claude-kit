// source-shell-gate-inline-fetch (KIT-T2207): a fetched page turned to text by `node -e` inside a `mktemp -d` folder writes no repo
// file and passes. A `<(` or `>` inside a single-quoted program is the program's text. A write through `process.argv[N]` passes only
// where the one command proves argument N lies in the folder it made; every other shape of it stays refused.
// Run: node hooks/source-shell-gate-inline-fetch.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const passed = (name, command) => check(`passes: ${name}`, hits(command).length === 0, JSON.stringify(hits(command)));
const refused = (name, command) => check(`refused: ${name}`, hits(command).length > 0, command);

const PARSE = `
const h=require("fs").readFileSync(process.argv[1],"utf8");
const t=h.replace(/<(script|style)[\\s\\S]*?<\\/\\1>/g,"").replace(/<h([1-6])[^>]*>/g,"\\n\\n## ").replace(/<[^>]+>/g,"").replace(/&#39;|&rsquo;/g,"\\x27").replace(/&lt;/g,"<").replace(/&gt;/g,">");`;
const PROG = `${PARSE}
require("fs").writeFileSync(process.argv[2],t);console.log(t.length)`;
const MAKE = 'd=$(mktemp -d)';
const FETCH = `curl -sSL --max-time 60 -o "$d/a.html" -w '%{http_code} %{size_download}\\n' https://example.com/`;
const ARGS = '"$d/a.html" "$d/a.txt"';
const call = (program, args = ARGS) => `${MAKE} && ${FETCH} && node -e '${program}' ${args} && cygpath -m "$d/a.txt" && head -c 28000 "$d/a.txt"`;
const WRITE = 'require("fs").writeFileSync(process.argv[1],"x>y")';
const made = (args, program = WRITE) => `${MAKE} && node -e '${program}' ${args}`;
const PROCESS_SUBSTITUTION_TEXT = '"x".replace(/<(a)>/,"")';

passed('the refused call', call(PROG));
passed('the smallest refused form', `node -e '"x".replace(/<(a)[\\s\\S]*?<\\/\\1>/g,"")'`);
passed('the program alone in the made folder', made(ARGS, PROG));
passed('a regular expression opening with <( in a single-quoted program', `node -e '${PROCESS_SUBSTITUTION_TEXT}'`);
passed('a write through an argument in the made folder', made('"$d/a"'));
passed('a braced folder name and a nested file', made('"${d}/a/b.txt"'));
passed('a quoted substitution', `d="$(mktemp -d)" && node -e '${WRITE}' "$d/a.txt"`);
passed('an arrow in an inline program before a run of another program', `node -e 'a=>a' && curl -o "$d/a.html" https://example.com/`);

refused('the program writing a literal source path', call(`${PARSE}require("fs").writeFileSync("src/a.rs",t)`));
refused('the program writing an argument that is a source path', call(PROG, '"$d/a.html" src/a.rs'));
refused('the program writing an unresolved variable', call(PROG, '"$d/a.html" "$OUT"'));
refused('the program writing under another variable', call(PROG, '"$d/a.html" "$e/a.txt"'));
refused('the program calling execSync', call(`${PROG};require("child_process").execSync("x")`));
refused('no mktemp assigns the folder', `d=/tmp/x && node -e '${WRITE}' "$d/a"`);
refused('an argument write with no folder at all', `node -e '${WRITE}' src/a.rs`);
refused('a redirect out of a single-quoted program', `node -e '${PROCESS_SUBSTITUTION_TEXT}' > src/a.rs`);
refused('a substitution beside a single-quoted program', `node -e '${PROCESS_SUBSTITUTION_TEXT}' "$(echo x > src/a.rs)"`);
refused('a shell-reaching program with <( in it', `node -e 'require("child_process").execSync("echo x > src/a.rs");${PROCESS_SUBSTITUTION_TEXT}'`);

refused('a binding that may not run', `false && ${MAKE}; node -e '${WRITE}' "$d/a"`);
refused('a binding an || skips', `${MAKE} || node -e '${WRITE}' "$d/a"`);
for (const [name, step] of [
  ['appended to', 'd+=src'],
  ['assigned again', 'd=.'],
  ['rebound by a default', ': "${d:=src}"'],
  ['rebound by read', 'read d <<< src'],
  ['rebound by eval', "eval 'd=src'"],
  ['rebound by printf -v', 'printf -v d src'],
  ['joined by a link into the repo', 'ln -s "$PWD/src/a.rs" "$d/a"'],
]) refused(`a folder ${name}`, `${MAKE} && ${step} && node -e '${WRITE}' "$d/a"`);
for (const [name, make] of [
  ['with -p', 'd=$(mktemp -d -p src)'],
  ['with a template', 'd=$(mktemp -d src/XXXX)'],
  ['after TMPDIR is set', `TMPDIR=src && ${MAKE}`],
  ['after mktemp is redefined', `mktemp(){ echo src; }; ${MAKE}`],
]) refused(`a folder made ${name}`, `${make} && node -e '${WRITE}' "$d/a"`);
for (const [name, args] of [
  ['climbing out of the folder', '"$d/../src/a.rs"'],
  ['holding a second variable', '"$d$e/a"'],
  ['unquoted', '$d'],
  ['missing', ''],
  ['shifted by a flag', '--x "$d/a"'],
]) refused(`a write argument ${name}`, made(args));
for (const [name, step] of [
  ['assigns an argument', 'process.argv[1]="src/a.rs"'],
  ['aliases the arguments', 'const a=process.argv;a[1]="src/a.rs"'],
  ['aliases process', 'const p=process;p["ar"+"gv"][1]="src/a.rs"'],
  ['splices the arguments', 'process.argv.splice(1,1,"src/a.rs")'],
  ['loads another module', 'require("./x.js")'],
]) refused(`a program that ${name}`, made('"$d/a"', `${step};${WRITE}`));
refused('a write function renamed to a read', made('src/a.rs', 'const {writeFileSync:readFileSync}=require("fs");readFileSync(process.argv[1],"x")'));
refused('a rename through arguments', made('"$d/a" src/a.rs', 'require("fs").renameSync(process.argv[1],process.argv[2])'));
refused('a path the program joins to an argument', made('"$d"', 'require("fs").writeFileSync(process.argv[1]+"/x","y")'));

console.log(`\nsource-shell-gate-inline-fetch: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

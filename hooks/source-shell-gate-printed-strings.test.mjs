// source-shell-gate-printed-strings (KIT-T2244): a quoted string a PowerShell line only prints names no command. A string that is
// run, piped on, held in a group or block, or holding a `$(` that copies stays judged, and bash is judged as before.
// Run: node hooks/source-shell-gate-printed-strings.test.mjs

import { maskPrintedStrings } from './lib/printed-strings.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};
const hits = (command, shell) => shellSourceWrites(command, { shell });
const passed = (command, shell = 'powershell') => check(`${shell} passes: ${command}`, hits(command, shell).length === 0, JSON.stringify(hits(command, shell)));
const refused = (command, shell = 'powershell') => check(`${shell} refused: ${command}`, hits(command, shell).length > 0);

const COPY = 'copy a.txt src/a.rs';

passed(String.raw`if(Test-Path 'E:\build\debug'){ 'STOP: destination already exists'; exit 0 }; $t=Get-Date; robocopy 'D:\dev\x\target\debug' 'E:\build\x\debug' /E /COPY:DAT /XD incremental; "robocopy exit $LASTEXITCODE (below 8 means no failures)"; 'copy took {0:n0} s' -f ((Get-Date)-$t).TotalSeconds; 'E: free GB:'; [int]((Get-PSDrive E).Free/1GB); exit 0`);
passed("'copy took {0:n0} s' -f ((Get-Date)-$t).TotalSeconds");
passed(`'${COPY}'; (Get-Date)`);
passed(`"${COPY} took $seconds"; (Get-Date)`);
passed(`Write-Output '${COPY}'; (Get-Date)`);
passed(`Write-Host "${COPY}" -ForegroundColor Red; (Get-Date)`);
passed(`echo '${COPY}'; (Get-Date)`);
passed(`printf '${COPY}'; (Get-Date)`);
passed(`$t=Get-Date\n'${COPY} {0}' -f ((Get-Date)-$t)`);
passed(`echo '${COPY}'`, 'bash');
passed(`printf '${COPY}'`, 'bash');

for (const run of [
  `& 'cp' a.txt src/a.rs`,
  `& "copy" a.txt src/a.rs; (Get-Date)`,
  `. 'cp' a.txt src/a.rs`,
  `Invoke-Expression '${COPY}'`,
  `iex '${COPY}'; (Get-Date)`,
  `bash -c '${COPY}'`,
  `cmd /c '${COPY}'`,
  `'${COPY}' | iex`,
  `'${COPY}' | Invoke-Expression`,
  `'${COPY}' | cmd`,
  `'${COPY}' | bash`,
  `'${COPY}' |\niex`,
  `'${COPY}'\n| iex`,
  `Write-Output '${COPY}' | iex`,
  `echo '${COPY}' | powershell -`,
  `"$(${COPY})"`,
  `Write-Host "done $(${COPY})"`,
  `'{0}' -f (${COPY})`,
  `'{0}' -f 1; ${COPY}`,
  `'${COPY}' -replace '.*', { iex $_.Value }`,
  `'${COPY} {0}' -f 1 -replace '.*', { iex $_.Value }`,
  `iex $(Get-Date; '${COPY}')`,
  `iex (& { '${COPY}' })`,
  `& { '${COPY}' } | iex`,
  `Write-Output '${COPY}' -OutVariable c; iex $c`,
  `'${COPY}' > src/a.rs`,
  `Write-Output 'x' > src/a.rs`,
  `function Write-Host($c){ iex $c }; Write-Host '${COPY}'`,
  `Set-Alias echo iex; echo '${COPY}'`,
  `# it's done\niex '${COPY}'`,
]) refused(run);
for (const run of [`'cp' a.txt src/a.rs`, `"cp" a.txt src/a.rs`, `echo '${COPY}' | bash`, `bash -c '${COPY}'`]) refused(run, 'bash');

check('the mask keeps the length and the quotes', maskPrintedStrings("'copy me'; x", 'powershell') === "'xxxxxxx'; x");
check('bash text is untouched', maskPrintedStrings(`'${COPY}'`, 'bash') === `'${COPY}'`);

console.log(`\nsource-shell-gate-printed-strings: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

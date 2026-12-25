// shell-substitutions-quoted (KIT-T2041): the end of a `$(...)` or backtick substitution is found reading quotes, escapes and
// nested substitutions, so a quoted parenthesis cannot close it early and hide what follows from the hook-entry-run check; a
// substitution that cannot be read exactly makes the line refused.
// Run: node hooks/shell-substitutions-quoted.test.mjs

import { runsHookEntry } from './legacy/lib/hook-entries.mjs';
import { substitutionBodies, substitutionEnd, substitutions } from './lib/shell-substitutions.mjs';

let fails = 0;
const check = (name, cond, detail = '') => { console.log(`  ${cond ? 'ok  ' : 'FAIL'}  ${name}${cond ? '' : `  ${detail}`}`); if (!cond) fails++; };

const HOOK = 'node hooks/agent-roster.mjs < p.json';
const HIDING = {
  'a single-quoted parenthesis': `echo $(echo ')' ; ${HOOK})`,
  'a double-quoted parenthesis': `echo $(echo ")" ; ${HOOK})`,
  'a backslash-escaped parenthesis': `echo $(echo \\) ; ${HOOK})`,
  'a nested substitution holding a quoted parenthesis': `echo $(echo $(echo ")") ; ${HOOK})`,
  'a nested backtick holding a quoted parenthesis': `echo $(echo \`echo ')'\` ; ${HOOK})`,
  'a quoted parenthesis inside double quotes': `echo "$(echo ')' ; ${HOOK})"`,
  'a quoted opener inside a quoted run': `echo $(echo "a $(echo ')') b" ; ${HOOK})`,
  'a backtick pair holding an escaped backtick': `echo \`echo \\\` ; ${HOOK}\``,
  'a process substitution': `cat <(echo ')' ; ${HOOK})`,
};
for (const [name, command] of Object.entries(HIDING)) {
  check(`a hook entry after ${name} is found`, runsHookEntry(command, 'Bash') === true, command);
}

const body = substitutionBodies(`echo $(echo ')' ; ${HOOK}) tail`, { shell: 'bash' });
check('the body runs to the real close parenthesis', body.length === 1 && body[0] === `echo ')' ; ${HOOK}`, JSON.stringify(body));
check('the end stands after the real close', substitutionEnd('$(a ")" b) c', 0, false) === 10);
check('a double-quoted substitution inside a double-quoted run is one span', substitutionBodies('x "$(echo "a)" b)" y').join('|') === 'echo "a)" b');
check('PowerShell reads a quoted parenthesis too', runsHookEntry(`Write-Output $(Write-Output ')' ; ${HOOK})`, 'PowerShell') === true);

const UNREADABLE = {
  'an unclosed substitution': 'echo $(echo hi',
  'an unclosed double quote inside': 'echo $(echo "hi)',
  'an unclosed single quote inside': "echo $(echo 'hi)",
  'an unbalanced nested substitution': 'echo $(echo $(echo hi)',
  'an unclosed backtick': 'echo `echo hi',
  'an unclosed process substitution': 'cat <(echo hi',
};
for (const [name, command] of Object.entries(UNREADABLE)) {
  check(`${name} is unreadable`, substitutions(command, { shell: 'bash' }).unreadable === true, command);
  check(`${name} is refused`, runsHookEntry(command, 'Bash') === true, command);
}
check('an unclosed substitution in PowerShell is refused', runsHookEntry('Write-Output $(Get-Date', 'PowerShell') === true);

const READABLE = [
  'echo $(echo ")" )',
  "echo $(echo ')' )",
  'echo "$(date)" done',
  'echo $(echo $(date) | cut -c1)',
  'echo `date`',
  "echo '$(' still literal",
  'echo \\$(not a substitution)',
  'git log --format="%h (%s)" -3',
  'echo "(" and ")"',
];
for (const command of READABLE) {
  check(`a readable line passes: ${command}`, substitutions(command, { shell: 'bash' }).unreadable === false && runsHookEntry(command, 'Bash') === false, command);
}

console.log(`\nshell-substitutions-quoted: ${fails ? `${fails} FAILED` : 'all passed'}`);
process.exit(fails ? 1 : 0);

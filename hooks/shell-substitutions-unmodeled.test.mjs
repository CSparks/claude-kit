// shell-substitutions-unmodeled (KIT-T2045): the substitution reader models plain words, single and double quotes, backslash
// escapes, nested `$(` and backticks and a simple `${name}`; any other construct inside a substitution, or in the outer text
// around one, makes the line unreadable, and hook-entry-run refuses an unreadable line. Table-driven: each construct the
// review named, then more of the same class.
// Run: node hooks/shell-substitutions-unmodeled.test.mjs

import { runsHookEntry } from './legacy/lib/hook-entries.mjs';
import { substitutions } from './lib/shell-substitutions.mjs';

let fails = 0;
const check = (name, cond, detail = '') => { console.log(`  ${cond ? 'ok  ' : 'FAIL'}  ${name}${cond ? '' : `  ${detail}`}`); if (!cond) fails++; };

const HOOK = 'node hooks/agent-roster.mjs < p.json';
const UNMODELED = {
  'a dollar-quoted string with an escaped quote': `echo $(echo $'a\\')' ; ${HOOK})`,
  'a dollar-quoted string, plain': "echo $(echo $'a b')",
  'a case statement with an unmatched parenthesis': `echo $(case x in a) echo ")" ;; esac ; ${HOOK})`,
  'a case statement, plain': 'echo $(case $x in a) echo 1;; esac)',
  'a comment holding a parenthesis': `echo $(echo a # )\n${HOOK}\n)`,
  'a comment at the start of the body': `echo $(# )\n${HOOK})`,
  'a heredoc body': `echo $(cat <<'EOF'\n)\n${HOOK}\nEOF\n)`,
  'an unquoted heredoc': 'echo $(cat <<EOF\nhi\nEOF\n)',
  'a here-string': 'echo $(cat <<< hi)',
  'double-parenthesis arithmetic': 'echo $((1+2))',
  'arithmetic with a nested group': 'echo $(( (1) + 2 ))',
  'a bare arithmetic command': 'echo $(( x = 1 ))',
  'old bracket arithmetic': 'echo $(echo $[1+2])',
  'a conditional expression': 'echo $([[ a =~ (b) ]] && echo y)',
  'a parameter expansion with an operator': 'echo $(echo ${x:-)})',
  'a parameter expansion with a quote': `echo $(echo \${x:-"a"})`,
  'a dollar-quoted string in the outer text': `echo $'a\\'b' $(date)`,
  'a heredoc in the outer text': `cat <<EOF\nit's\nEOF\n$(date)`,
  'a comment with an apostrophe in the outer text': `echo a # it's\n$(date)`,
  'an unclosed quote in the outer text': `echo it's $(date)`,
  'a stray closing parenthesis in the outer text': 'echo a ) $(date)',
  'an unclosed parenthesis in the outer text': 'echo ( $(date)',
  'a nested dollar-quoted string': 'echo $(echo $(echo $\'x\'))',
  'a quoted run holding an unmodeled construct': `echo "$(echo $'a\\') ; ${HOOK})"`,
  'a backtick pair never closed': 'echo `date',
  'a trailing comment in the outer text': 'echo "a # b" # not here',
  'an arithmetic opener never closed': 'echo $((',
  'a process substitution with arithmetic': 'cat <(echo $((1)))',
};
for (const [name, command] of Object.entries(UNMODELED)) {
  check(`${name}: unreadable`, substitutions(command, { shell: 'bash' }).unreadable === true, command);
  check(`${name}: refused`, runsHookEntry(command, 'Bash') === true, command);
}

const POWERSHELL = {
  'a here-string': `Write-Output $(@'\n)\n'@)`,
  'a block comment': 'Write-Output $(<# ) #> Get-Date)',
  'a line comment': `Write-Output $(Get-Date # )\n${HOOK})`,
};
for (const [name, command] of Object.entries(POWERSHELL)) {
  check(`PowerShell ${name}: unreadable`, substitutions(command, { shell: 'powershell' }).unreadable === true, command);
  check(`PowerShell ${name}: refused`, runsHookEntry(command, 'PowerShell') === true, command);
}

const MODELED = [
  'echo $(date)',
  'echo "$(date)" done',
  'echo `date`',
  'echo $(echo ")" )',
  "echo $(echo ')' )",
  'echo $(echo $(echo "a b") | cut -c1)',
  'echo $(echo ${HOME})',
  'echo $(echo ${#x} ${1} ${@})',
  'echo $(echo a#b)',
  'echo $(echo "x # y")',
  "echo $(echo 'x << y')",
  'echo a#b',
  'echo $(cd x && ls) | wc -l',
  'echo $(f() { echo hi; }; f)',
  'git log --format="%h (%s)" -3',
  'echo "(" and ")"',
  "echo '$(' literal",
  'echo \\$(escaped)',
  'echo "$"x',
];
for (const command of MODELED) {
  check(`a modeled line is readable: ${command}`, substitutions(command, { shell: 'bash' }).unreadable === false, command);
}
check('a modeled line that runs no hook entry passes', runsHookEntry('echo $(echo ${HOME}) done', 'Bash') === false);
check('a hook entry in a modeled substitution is still found', runsHookEntry(`echo $(echo "a)" ; ${HOOK})`, 'Bash') === true);

console.log(`\nshell-substitutions-unmodeled: ${fails ? `${fails} FAILED` : 'all passed'}`);
process.exit(fails ? 1 : 0);

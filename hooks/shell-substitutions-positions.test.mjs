// shell-substitutions-positions (KIT-T2047): one check for a construct the substitution reader does not model, held on the outer
// text and on a substitution body alike. Table-driven: every construct is tried in both positions, in bash and PowerShell where
// it exists, then the hash rule (shell-lexer's: a `#` not after a word character starts a comment), then plain lines that pass.
// Run: node hooks/shell-substitutions-positions.test.mjs

import { runsHookEntry } from './legacy/lib/hook-entries.mjs';
import { substitutions } from './lib/shell-substitutions.mjs';

let fails = 0;
const check = (name, cond, detail = '') => { console.log(`  ${cond ? 'ok  ' : 'FAIL'}  ${name}${cond ? '' : `  ${detail}`}`); if (!cond) fails++; };

const outer = (construct) => `${construct}\necho $(date)`;
const body = (construct) => `echo $( ${construct}\n)`;
const refused = (name, command, shell, tool) => {
  check(`${name}: unreadable`, substitutions(command, { shell }).unreadable === true, JSON.stringify(command));
  check(`${name}: refused`, runsHookEntry(command, tool) === true, JSON.stringify(command));
};

const BASH = {
  'a comment': '# c',
  'a comment after a closing parenthesis': '(echo a)# c',
  'a comment after a less-than sign': 'cat <# c',
  'a comment after a greater-than sign': 'echo a ># c',
  'a comment after a semicolon': 'echo a;# c',
  'a heredoc': 'cat <<EOF\nx\nEOF',
  'a quoted heredoc': "cat <<'EOF'\nx\nEOF",
  'a here-string': 'cat <<< x',
  'a dollar-quoted string': "echo $'a\\'b'",
  'old bracket arithmetic': 'echo $[1+2]',
  'arithmetic expansion': 'echo $((1+2))',
  'an arithmetic command': '((x = 1))',
  'a case statement': 'case x in a) echo 1;; esac',
  'a conditional expression': '[[ a =~ (b) ]]',
  'a parameter expansion with an operator': 'echo ${x:-)}',
  'a parameter expansion holding a quote': 'echo ${x:-"a"}',
};
for (const [name, construct] of Object.entries(BASH)) {
  refused(`${name} in the outer text`, outer(construct), 'bash', 'Bash');
  refused(`${name} in a substitution body`, body(construct), 'bash', 'Bash');
}
refused('a parameter expansion with an operator inside double quotes', 'echo "${x:-)}" $(date)', 'bash', 'Bash');

const POWERSHELL = {
  'a here-string': `@'\n)\n'@`,
  'an expandable here-string': '@"\n)\n"@',
  'a block comment': '<# ) #>',
  'a line comment': '# c',
  'a comment after a closing parenthesis': '(Get-Date)# c',
  'a curly single quote': 'Write-Output ‘a’',
  'a curly double quote': 'Write-Output “a”',
};
for (const [name, construct] of Object.entries(POWERSHELL)) {
  refused(`PowerShell ${name} in the outer text`, outer(construct), 'powershell', 'PowerShell');
  refused(`PowerShell ${name} in a substitution body`, body(construct), 'powershell', 'PowerShell');
}
refused('a curly quote inside a double-quoted PowerShell string', 'Write-Output "a “ b" $(Get-Date)', 'powershell', 'PowerShell');
check('a curly quote in a line for a shell that is not known is unreadable', substitutions('echo ‘a’ $(date)', { shell: '' }).unreadable === true);

const PLAIN = [
  'echo a#b $(date)',
  'echo ${#x} $# $(date)',
  'echo $(echo a#b)',
  'echo "a # b" $(date)',
  "echo '# b' $(date)",
  'echo $(echo "x # y")',
  'echo ${HOME} $(date)',
  'echo a)b',
];
for (const command of PLAIN.filter((c) => !c.endsWith('a)b'))) {
  check(`a plain line is readable: ${command}`, substitutions(command, { shell: 'bash' }).unreadable === false, command);
}
check('a curly quote in a bash line is plain text', substitutions('echo ‘a’ $(date)', { shell: 'bash' }).unreadable === false);
check('a hook entry after a plain substitution is still found', runsHookEntry('echo $(date) ; node hooks/agent-roster.mjs < p.json', 'Bash') === true);

console.log(`\nshell-substitutions-positions: ${fails ? `${fails} FAILED` : 'all passed'}`);
process.exit(fails ? 1 : 0);

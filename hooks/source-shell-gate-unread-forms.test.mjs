// source-shell-gate-unread-forms (KIT-T1971): a form the scan cuts or splits and cannot read exactly is judged whole, never trusted.
// A kit verb's quoted prose is data, but a backtick or `$( )` in it runs; in a command whose quoting is ambiguous every piece that
// runs a substitution is searched for write words. A substitution span that holds a `case`, a comment or an open `${` runs to the
// end of the text. Run: node hooks/source-shell-gate-unread-forms.test.mjs

import { substitutionBodies, heredocSubstitutions } from './lib/printer-substitutions.mjs';
import { substitutions } from './lib/lead-command-walk.mjs';
import { backtickSpan } from './lib/backtick-span.mjs';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });

const RUNS = [
  ['a backtick that closes a kit note', 'cap note "`cp a.txt src/b.rs`"'],
  ['a backtick inside a kit note', 'cap note "see `cp a.txt src/b.rs` now"'],
  ['a backtick that closes a kit search', 'q code "`cp a.txt src/b.rs`"'],
  ['a $( ) that closes a kit note', 'cap note "$(cp a.txt src/b.rs)"'],
];
for (const [name, command] of RUNS) check(`runs: ${name}`, hits(command).length > 0);

const NESTED = [
  ['a printer', 'echo `echo \\`cp a.txt src/b.rs\\``'],
  ['a git call', 'git log `echo \\`cp a.txt src/b.rs\\``'],
  ['a reader', 'grep x `echo \\`cp a.txt src/b.rs\\`` notes.md'],
  ['an unquoted heredoc body', 'python - <<EOF\nprint("`echo \\`cp a.txt src/b.rs\\``")\nEOF'],
];
for (const [name, command] of NESTED) check(`runs: a backtick substitution nested in another under ${name}`, hits(command).length > 0);
check('a backtick span undoes its escapes and ends at the first bare backtick', backtickSpan('a \\`b\\` c` d', 0).body === 'a `b` c');

const TEXT = [
  ['a kit note with copy prose', 'cap note "copy rows"'],
  ['a kit search with copy prose', 'q code "copy rows"'],
  ['a kit note whose backtick holds no write word', 'cap note "use `ls` here"'],
];
for (const [name, command] of TEXT) check(`text, not a write: ${name}`, hits(command).length === 0);

const SPANS = [
  ['a case clause', 'echo $(case x in x) cp a b;; esac)', 'case x in x) cp a b;; esac)'],
  ['a comment', 'echo $(echo # )\ncp a b)', 'echo # )\ncp a b)'],
  ['an open parameter brace', 'echo $(echo ${X:-)} ; cp a b)', 'echo ${X:-)} ; cp a b)'],
];
for (const [name, text, run] of SPANS) {
  check(`printer span to the end: ${name}`, substitutionBodies(text).join('|') === run);
  check(`lead walk span to the end: ${name}`, substitutions(text, 'bash').join('|') === run);
  check(`heredoc span to the end: ${name}`, heredocSubstitutions(text).join('|') === run);
}
check('a balanced brace and a word-inner hash close at the paren', substitutionBodies('echo $(echo ${A} a#b) x').join('|') === 'echo ${A} a#b');
check('the heredoc reader ignores quotes outside a span and keeps them inside', heredocSubstitutions(`it's $(echo ')') "x" $(b)`).join('|') === "echo ')'|b");

console.log(`\nsource-shell-gate-unread-forms: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);

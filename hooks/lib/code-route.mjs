// code-route — what a refusal says when the words it refused are a program handed to node, python or perl (KIT-T2176,
// KIT-T2186): quoting advice does not help there.
//
//   codeRefusal(found)          -> the refusal's text for a hit of the code rules, or ''
//   codeRouteNote(command)      -> a further line for any other refusal of a line that hands a program inline, or ''

const HANDS_CODE = /\b(?:node|python[\d.]*|perl)\b[^\n;|&]*(?:<<|\s-[A-Za-z]*[ceE]\s)/;

export const CODE_ROUTE = 'To change source, use the Edit or Write tool. A program that writes elsewhere names each path as a literal in its code, '
  + 'or goes in a scratch file made with the Write tool and run by name (python <scratchpad>/x.py, node <scratchpad>/x.mjs).';

export const codeRefusal = (found) => (found.ambiguity?.code ? `a program handed to an interpreter may write a source file: ${found.ambiguity.reason}.\n  ${CODE_ROUTE}` : '');

export const codeRouteNote = (command) => (HANDS_CODE.test(String(command))
  ? `  If the matched word stands inside the program handed to node, python or perl, the check read the program as shell text. ${CODE_ROUTE}\n`
  : '');

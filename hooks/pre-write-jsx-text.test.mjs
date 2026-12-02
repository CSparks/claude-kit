// pre-write `magic-numbers` (KIT-T1694): digits in the rendered text of JSX (a phone number, "Est. 2005", the numbered headings of a
// legal page) are copy, not constants. A numeric literal in an expression, an attribute value or plain code still blocks.
// Run: node hooks/pre-write-jsx-text.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { cleanup, hook, repo as plainRepo, reporter } from './test-harness.mjs';

const { ok, done } = reporter('pre-write-jsx-text');
const BLOCK = 2;

try {
  const repo = plainRepo();
  mkdirSync(join(repo, 'src'), { recursive: true });
  const verdict = (name, content) => hook('pre-write.mjs', { tool_name: 'Write', tool_input: { file_path: join(repo, 'src', name), content } }, repo);
  const page = (body) => `export default function Page({ name, items }) {\n  return (\n    <main>\n${body}\n    </main>\n  );\n}\n`;
  const passes = (label, body, name = 'Page.tsx') => ok(`${label} passes`, verdict(name, page(body)).code === 0);
  const blocks = (label, body, name = 'Page.tsx') => { const r = verdict(name, page(body)); ok(`${label} blocks`, r.code === BLOCK && r.out.includes('Magic numbers')); };

  passes('KIT-T1694: a phone number in a paragraph', '      <p>Call (214) 555-0100 today</p>');
  passes('KIT-T1694: a numbered legal heading', '      <h2>3. Intellectual Property</h2>');
  passes('KIT-T1694: "Est. 2005" in a span', '      <span>Est. 2005</span>');
  passes('KIT-T1694: text spread over several lines', '      <p>\n        We opened in 2005 and now run 37 clinics.\n      </p>');
  passes('KIT-T1694: text beside an expression', '      <p>Since 2005 {name}</p>');
  passes('KIT-T1694: text in a fragment', '      <>Est. 2005</>');
  passes('KIT-T1694: text in nested elements', '      <section><div><b>Open 24 hours</b> every day, call 800-555-0199</div></section>');
  passes('KIT-T1694: an apostrophe in the text before the digits', "      <p>We don't sell data.</p>\n      <p>Write to PO Box 4471</p>");
  passes('KIT-T1694: text of an element returned by a map', '      {items.map((x) => <li key={x}>3. Terms of use</li>)}');
  passes('KIT-T1694: the same copy in a .jsx file', '      <h2>4. Information we collect</h2>', 'Page.jsx');
  passes('KIT-T1694: text after a self-closing element', '      <p><br />Fax 214-555-0101</p>');

  blocks('KIT-T1694 control: a bare number in an expression child', '      <p>Since 2005 {count + 37}</p>');
  blocks('KIT-T1694 control: a bare number in an attribute expression', '      <div tabIndex={5}>Est. 2005</div>');
  blocks('KIT-T1694 control: an icon size attribute', '      <Icon size={14} aria-hidden />');
  blocks('KIT-T1694 control: a bare number in a map beside the copy', '      {items.map((x) => <li key={x} data-n={x * 37}>3. Terms</li>)}');
  blocks('KIT-T1694 control: a comparison of a number in code', '      {items.length < 37 ? <p>few</p> : null}');
  blocks('KIT-T1694 control: a generic call with a number', '      {useThing<number>(42)}');
  const PLAIN = 'export function f(g) {\n  return g(0, 14);\n}\n';
  ok('KIT-T1694 control: a bare number in plain code of a .tsx blocks', verdict('Page.tsx', PLAIN).code === BLOCK);
  ok('KIT-T1694 control: a bare number in plain code after JSX blocks', verdict('Page.tsx', `${page('      <p>Est. 2005</p>')}${PLAIN}`).code === BLOCK);
  ok('KIT-T1694 control: a .ts file keeps every literal judged', verdict('lib.ts', PLAIN).code === BLOCK);
  ok('KIT-T1694 control: a comparison in a .ts file blocks', verdict('lib.ts', 'export function f(a) {\n  return a < 37;\n}\n').code === BLOCK);

  const file = join(repo, 'src', 'Edit.tsx');
  const before = page('      <p>PLACEHOLDER</p>');
  writeFileSync(file, before);
  const edit = (new_string) => hook('pre-write.mjs', { tool_name: 'Edit', tool_input: { file_path: file, old_string: 'PLACEHOLDER', new_string } }, repo);
  ok('KIT-T1694: an Edit putting a phone number into JSX text passes', edit('Call (214) 555-0100').code === 0);
} finally {
  cleanup();
}
done();

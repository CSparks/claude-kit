// pre-write comment checks (KIT-T2253): comment-shaped text inside a string literal is string data, judged with the
// state the whole file holds at an Edit fragment's offset; a real comment is still judged, and a place or language
// the scanner cannot resolve keeps the raw fragment.
// Run: node hooks/pre-write-comment-string.test.mjs

import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { cleanup, hook, reporter, tmpDir } from './test-harness.mjs';

const { ok, done } = reporter('pre-write-comment-string');

const STORY = 'since ST-T9 the cache is rebuilt';
const SHAPED = `// ${STORY}`;
const lines = (...rows) => [...rows, ''].join('\n');

try {
  const repo = tmpDir('pw-comment-string-');
  execFileSync('git', ['init', '-q'], { cwd: repo, stdio: 'ignore' });
  mkdirSync(join(repo, '.ai'));
  const onDisk = (name, text) => {
    const file = join(repo, name);
    writeFileSync(file, text);
    return file;
  };
  const edit = (file, oldString, newString, more = {}) =>
    hook('pre-write.mjs', { tool_input: { file_path: file, old_string: oldString, new_string: newString, ...more } }, repo);
  const write = (name, content) => hook('pre-write.mjs', { tool_input: { file_path: join(repo, name), content } }, repo);
  const narrates = (r) => r.code === 2 && r.out.includes('comment-narration');

  const fixture = onDisk('fixture.test.mjs', lines(`export const a = '${SHAPED}';`));
  const midString = edit(fixture, SHAPED, `${SHAPED} on start`);
  ok('a fragment that starts just inside a quote is string data', midString.code === 0);

  const template = onDisk('template.mjs', lines('export const t = `head', SHAPED, 'tail`;'));
  ok('a comment-shaped line inside a multi-line template is string data', edit(template, SHAPED, `${SHAPED} on start`).code === 0);
  ok('a Write of a template literal with a comment-shaped line passes', write('whole.mjs', lines('export const t = `head', SHAPED, 'tail`;')).code === 0);

  const hashes = Array.from({ length: 25 }, (_, i) => `// row ${i}`);
  const long = onDisk('long.mjs', lines('export const t = `', ...hashes, '`;'));
  ok('a long run of comment-shaped lines inside a template is no comment block', edit(long, hashes.join('\n'), `${hashes.join('\n')}\n// last`).code === 0);

  const closing = onDisk('closing.mjs', lines(`export const a = '${SHAPED}';`, 'export const b = 1;'));
  const added = edit(closing, `${SHAPED}';\nexport`, `${SHAPED}';\n// since ST-T4 the loader owns it\nexport`);
  ok('a real comment after the string closes is refused', narrates(added));
  ok('only the real comment is reported, on its fragment line', added.out.includes('2: recounts ticket history') && !added.out.includes('1: recounts'));

  const stale = edit(closing, 'no such text', `${SHAPED}';\n// since ST-T4 the loader owns it`);
  ok('a stale old_string keeps the raw fragment', narrates(stale) && stale.out.includes('1: recounts'));
  const twice = onDisk('twice.mjs', lines("export const a = 'x';", "export const b = 'x';"));
  const sites = edit(twice, "x';", `${SHAPED}';\n// since ST-T4 the loader owns it`, { replace_all: true });
  ok('a two-site replace_all keeps the raw fragment', narrates(sites) && sites.out.includes('1: recounts'));
  ok('a missing file keeps the raw fragment', narrates(edit(join(repo, 'absent.mjs'), 'a', `${SHAPED}';`)));

  const rust = onDisk('lifetime.rs', lines("pub fn name() -> &'static str { \"n\" }", 'pub fn other() {}'));
  ok('control: a Rust lifetime tick hides no comment below it', narrates(edit(rust, 'pub fn other() {}', `${SHAPED}\npub fn other() {}`)));

  const lost = onDisk('nested.mjs', lines('export const u = `${`http://host`}`;', 'export const b = 1;'));
  ok('control: a file the scanner loses its place in still refuses a real comment', narrates(edit(lost, 'export const b = 1;', `${SHAPED}\nexport const b = 1;`)));
  const quoted = onDisk('quote.jsx', lines("export const P = () => <p>it's</p>;", 'export const b = 1;'));
  ok('control: an unpaired apostrophe in JSX text hides no comment', narrates(edit(quoted, 'export const b = 1;', `${SHAPED}\nexport const b = 1;`)));

  const fields = onDisk('fields.mjs', lines('class A { m() { this.#q = `', 'a', '`; } }', 'const b = 1;', 'const t = `', 'b', '`;', 'class B { m() { this.#r = `', 'c', '`; } }'));
  ok('control: private fields opening templates hide no comment', narrates(edit(fields, 'const b = 1;', `${SHAPED}\nconst b = 1;`)));

  const inside = lines('export const s = (v) => `head ${', SHAPED, '  v', '} tail`;');
  ok('control: a Write with a comment inside a multi-line interpolation is refused', narrates(write('interp.mjs', inside)));
  const interp = onDisk('interp-edit.mjs', lines('export const s = (v) => `head ${', '  v', '} tail`;'));
  ok('control: an Edit adding a comment inside a multi-line interpolation is refused', narrates(edit(interp, '  v\n', `${SHAPED}\n  v\n`)));
  const nested = lines('export const s = (x) => `a ${ x.map((i) => `b`).filter(() => {', SHAPED, '  return true; }) } c`;');
  ok('control: a comment below a nested template in an open interpolation is refused', narrates(write('nest.mjs', nested)));
  const inline = lines('export const t = `n ${v.join(\', \')} of ${max}`;', `export const a = '${SHAPED}';`);
  ok('an interpolation closed on its line leaves string data readable', edit(onDisk('inline.mjs', inline), SHAPED, `${SHAPED} on start`).code === 0);

  ok('control: a narrating block comment is refused', narrates(write('block.mjs', lines('/*', ` * ${STORY}`, ' */', 'export const a = 1;'))));
} finally {
  cleanup();
}

done();

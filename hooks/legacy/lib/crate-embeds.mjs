// crate-embeds.mjs — which crates compile a committed file into themselves through include_str!, include_bytes! or include!.
//
//   embeddedChanges({ root, files, git }) -> [{ file, crate, name, embedder }]
//     files: repo-relative paths of the commit; name: the embedding crate's package name; embedder: the .rs file naming it
//   targetedTest(name, rel) -> the cargo call that runs the tests of one crate-relative source or test file
//
// The path is a string literal, relative to the embedding file, or concat!(env!("CARGO_MANIFEST_DIR"), "...") from its
// crate. Any other argument names no file. An include! of a .rs file inside its own crate is ordinary source, not reported.
// A file embedded as documentation (doc = include_str!) counts only when it holds a Rust doctest, run with --doc.

import { readFileSync } from 'node:fs';
import { basename, join, posix } from 'node:path';
import { crateOf } from '../../lib/doc-tree-gates.mjs';

const MACRO = 'include(_str|_bytes)?!';
const LITERAL = '"([^"\\\\]+)"';
const FROM_MANIFEST = `concat!\\s*\\(\\s*env!\\s*\\(\\s*"CARGO_MANIFEST_DIR"\\s*\\)\\s*,\\s*${LITERAL}\\s*,?\\s*\\)`;
const EMBED = new RegExp(`(\\bdoc\\s*=\\s*)?\\b${MACRO}\\s*[([{]\\s*(?:${LITERAL}|${FROM_MANIFEST})\\s*,?\\s*[)\\]}]`, 'g');
const FENCE = /^\s*```\s*([\w,-]*)/;
const RUST_FENCE = /^$|^(rust|no_run|should_panic|compile_fail|edition\d+)\b/;
const PACKAGE_NAME = /^\s*\[package\][^[]*?^\s*name\s*=\s*"([^"]+)"/m;
const ROOT_STEMS = new Set(['lib', 'main', 'mod']);

function read(root, rel) {
  try {
    return readFileSync(join(root, rel), 'utf8');
  } catch {
    return '';
  }
}

function embeddedPaths(text, embedder, crate) {
  const code = text.replace(/^\s*\/\/.*$/gm, '');
  return [...code.matchAll(EMBED)].map(([, doc, , relative, fromManifest]) => ({
    doc: Boolean(doc),
    file: relative ? posix.join(posix.dirname(embedder), relative) : posix.join(crate, `.${fromManifest}`),
  }));
}

function hasDoctest(text) {
  let open = false;
  for (const line of text.split('\n')) {
    const fence = FENCE.exec(line);
    if (!fence) continue;
    if (!open && RUST_FENCE.test(fence[1])) return true;
    open = !open;
  }
  return false;
}

export function embeddedChanges({ root, files, git }) {
  if (!files.length) return [];
  const wanted = new Set(files);
  const embedders = git(['-C', root, 'grep', '--untracked', '-l', '-E', MACRO, '--', '*.rs']).split('\n').filter(Boolean);
  const found = [];
  for (const embedder of embedders) {
    const crate = crateOf(root, embedder);
    if (crate === null) continue;
    for (const { file, doc } of embeddedPaths(read(root, embedder), embedder, crate)) {
      if (!wanted.has(file) || (file.endsWith('.rs') && crateOf(root, file) === crate)) continue;
      if (doc && !hasDoctest(read(root, file))) continue;
      if (found.some((e) => e.file === file && e.embedder === embedder)) continue;
      const name = PACKAGE_NAME.exec(read(root, posix.join(crate, 'Cargo.toml')))?.[1] ?? basename(join(root, crate));
      found.push({ file, crate, name, embedder, doc });
    }
  }
  return found;
}

export function targetedTest(name, rel) {
  const stem = basename(rel, '.rs');
  const [top, second] = rel.split('/');
  if (top === 'tests') return `cargo test -p ${name} --test ${basename(second, '.rs')}`;
  if (top === 'src' && second === 'bin') return `cargo test -p ${name} --bin ${stem}`;
  const module = ROOT_STEMS.has(stem) ? basename(posix.dirname(rel)) : stem;
  return `cargo test -p ${name} --lib -- ${module === 'src' ? '<test name>' : module}`;
}

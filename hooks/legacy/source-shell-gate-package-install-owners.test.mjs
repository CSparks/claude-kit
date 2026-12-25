#!/usr/bin/env node
// source-shell-gate-package-install-owners.test.mjs — an `install` that a command looks like owning, in a form its owner
// list does not hold, still blocks, quoted exactly or not (KIT-T1521). Split from
// source-shell-gate-package-install.test.mjs so each suite finishes inside one foreground call.
// Run: node hooks/source-shell-gate-package-install-owners.test.mjs

import { AMBIGUOUS, BLOCK, wrappedHarness } from '../source-shell-gate-wrapped-harness.mjs';

const { ok, src, finish } = wrappedHarness('source-shell-gate-package-install-owners');

try {
  const ownerForms = [
    ['cmake -E running a command', 'cmake -E env install a.rs src/b.rs'],
    ['cmake --build without the install target', 'cmake --build . install a.rs src/b.rs'],
    ['cmake --build with install after the native-tool separator', 'cmake --build . --target all -- install a.rs src/b.rs'],
    ['meson devenv running a command', 'meson devenv install a.rs src/b.rs'],
    ['env running install', 'env install a.rs src/b.rs'],
    ['pnpm with a workspace-root flag before exec', 'pnpm -w exec install a.rs src/b.rs'],
    ['a manager option that is another manager option', 'cargo --prefix exec install a.rs src/b.rs'],
    ['a value option that took install as its value', 'npm --prefix install a.rs src/b.rs'],
    ['an option the manager does not list', 'apt-get --frobnicate exec install a.rs src/b.rs'],
    ['a name that is an object property', 'constructor install a.rs src/b.rs'],
  ];
  for (const [name, command] of ownerForms) {
    ok(`source gate blocks ${name}`, src(command) === BLOCK);
    ok(`ambiguous quoting: source gate blocks ${name}`, src(AMBIGUOUS + command) === BLOCK);
  }
} finally {
  finish();
}

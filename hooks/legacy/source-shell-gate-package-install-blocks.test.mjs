#!/usr/bin/env node
// source-shell-gate-package-install-blocks.test.mjs — the coreutils `install` leading a command and a real redirect still
// block beside the package-manager installs that pass (KIT-T1446, KIT-T1521). Split from
// source-shell-gate-package-install.test.mjs so each suite finishes inside one foreground call.
// Run: node hooks/source-shell-gate-package-install-blocks.test.mjs

import { BLOCK, wrappedHarness } from '../source-shell-gate-wrapped-harness.mjs';

const { ok, src, finish } = wrappedHarness('source-shell-gate-package-install-blocks');

try {
  const blocks = [
    ['coreutils install of a source file', 'install -m 755 a.sh src/b.rs'],
    ['a backslash-escaped install (KIT-T1528)', 'in\\stall -m 755 a.sh src/b.rs'],
    ['a backslash-escaped cp (KIT-T1528)', 'c\\p a.sh src/b.rs'],
    ['a quoted cp (KIT-T1528)', "c'p' a.sh src/b.rs"],
    ['a partly quoted install (KIT-T1528)', 'in"st"all -m 755 a.sh src/b.rs'],
    ['coreutils install after an npm segment', 'npm -v && install a.sh src/b.rs'],
    ['coreutils install after an npm call in a container body', 'docker run --rm node sh -c "npm -v && install a.sh src/b.rs"'],
    ['coreutils install after npm and a semicolon', 'npm run build; install a.sh src/b.rs'],
    ['an npm install redirected into a source file', 'npm install x@1 > src/b.rs'],
    ['an npm segment then a redirect', 'npm install x@1 && echo y > src/b.rs'],
    ['a manager named as an assignment value', 'FOO=npm install a.sh src/b.rs'],
    ['a manager named as the value of a wrapper flag', 'sudo -u npm install a.sh src/b.rs'],
    ['a manager named as an ssh option value', 'ssh -i npm host install a.sh src/b.rs'],
    ['one npm install beside a coreutils install', 'npm install x@1 && install a.sh src/b.rs'],
    ['coreutils install with a mode and a source file', 'install -m 644 a.rs src/b.rs'],
    ['sudo install of a source file', 'sudo install a.rs src/b.rs'],
    ['sudo with options then install', 'sudo -E -u root install -m 644 a.rs src/b.rs'],
    ['install by its path', '/usr/bin/install a.rs src/b.rs'],
    ['install in a subshell', '(install a.rs src/b.rs)'],
    ['install after a pipe', 'echo x | install a.rs src/b.rs'],
    ['install after ||', 'false || install a.rs src/b.rs'],
    ['install in a find -exec clause', 'find . -name "*.rs" -exec install {} src/b.rs \\;'],
    ['install in a container shell body', 'docker run --rm node sh -c "install a.sh src/b.rs"'],
    ['install in a substitution', 'echo "$(install a.rs src/b.rs)"'],
    ['cp of a source file', 'cp a.rs src/b.rs'],
    ['rustup then a coreutils install', 'rustup toolchain install 1.95.0 && install a.rs src/b.rs'],
    ['rustup toolchain install redirected into a source file', 'rustup toolchain install 1.95.0 > src/b.rs'],
    ['a build tool install redirected into a source file', 'ninja -C build install > src/b.rs'],
    ['make install redirected into a source file', 'make install >> src/b.rs'],
  ];
  for (const [name, command] of blocks) ok(`source gate blocks ${name}`, src(command) === BLOCK);
} finally {
  finish();
}

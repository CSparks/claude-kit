#!/usr/bin/env node
// source-shell-gate-package-install-wrappers.test.mjs — an `install` behind an unknown tool, a wrapper or an interpreter
// that owns none still blocks (KIT-T1521). Split from source-shell-gate-package-install.test.mjs so each suite finishes
// inside one foreground call.
// Run: node hooks/source-shell-gate-package-install-wrappers.test.mjs

import { BLOCK, wrappedHarness } from '../source-shell-gate-wrapped-harness.mjs';

const { ok, src, finish } = wrappedHarness('source-shell-gate-package-install-wrappers');

try {
  const blocks = [
    ['an unknown tool with an install argument', 'frobnicate install a.rs src/b.rs'],
    ['python with an install argument', 'python install a.rs src/b.rs'],
    ['python -m of an unknown module named install', 'python -m install a.rs src/b.rs'],
    ['python -m of an unknown module before install', 'python -m frobnicate install a.rs src/b.rs'],
    ['python -m pip then a coreutils install', 'python -m pip install xlrd && install a.rs src/b.rs'],
    ['python -m pip install redirected into a source file', 'python -m pip install xlrd > src/b.rs'],
    ['an npm exec install argument', 'npm exec install a.rs src/b.rs'],
    ['a manager named as a later operand', 'foo npm install a.sh src/b.rs'],
    ['a manager named as a container image', 'docker run --rm npm install a.sh src/b.rs'],
    ['a manager as an option value of the container shell body', 'docker run --rm node sh -c "foo --npm npm install a.sh src/b.rs"'],
    ['a rustup subcommand that is not a toolchain install', 'rustup run install a.rs src/b.rs'],
    ['install behind busybox', 'busybox install a.rs src/b.rs'],
    ['install behind fakeroot', 'fakeroot install a.rs src/b.rs'],
    ['install behind chroot', 'chroot /newroot install a.rs src/b.rs'],
    ['a manager in the chroot directory slot', 'chroot npm install a.rs src/b.rs'],
    ['install behind strace', 'strace -o out install a.rs src/b.rs'],
    ['install behind flock', 'flock /tmp/lock install a.rs src/b.rs'],
    ['a manager in the flock file slot', 'flock npm install a.rs src/b.rs'],
    ['install behind nsenter', 'nsenter -t 1 -m install a.rs src/b.rs'],
    ['install behind taskset', 'taskset 0x1 install a.rs src/b.rs'],
    ['a manager in the taskset mask slot', 'taskset npm install a.rs src/b.rs'],
    ['install behind parallel', 'parallel install a.rs src/b.rs'],
    ['install behind wsl', 'wsl -d Ubuntu -- install a.rs src/b.rs'],
    ['install after a substitution inside a manager call', 'npm install $(install a.rs src/b.rs)'],
    ['install after an assignment of a substitution', 'X=$(date +%s) install a.rs src/b.rs'],
    ['install in a group', '{ install a.rs src/b.rs; }'],
  ];
  for (const [name, command] of blocks) ok(`source gate blocks ${name}`, src(command) === BLOCK);
} finally {
  finish();
}

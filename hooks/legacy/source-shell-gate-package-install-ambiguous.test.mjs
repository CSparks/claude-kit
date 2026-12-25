#!/usr/bin/env node
// source-shell-gate-package-install-ambiguous.test.mjs — under untrusted quoting a coreutils `install` still blocks
// (KIT-T1521, KIT-T1528). Split from source-shell-gate-package-install.test.mjs so each suite finishes inside one
// foreground call.
// Run: node hooks/source-shell-gate-package-install-ambiguous.test.mjs

import { AMBIGUOUS, BLOCK, wrappedHarness } from '../source-shell-gate-wrapped-harness.mjs';

const { ok, src, finish } = wrappedHarness('source-shell-gate-package-install-ambiguous');

try {
  const blindOpeners = [
    ['a command substitution', 'echo $(install a.rs src/b.rs)'],
    ['a backtick', 'echo `install a.rs src/b.rs`'],
    ['a process substitution', 'cat <(install a.rs src/b.rs)'],
    ['a subshell', '(install a.rs src/b.rs)'],
    ['a brace group', '{ install a.rs src/b.rs; }'],
    ['an assignment of a substitution', 'X=$(pwd) install a.rs src/b.rs'],
    ['an unknown command word', 'frobnicate install a.rs src/b.rs'],
    ['a manager named as a later operand', 'foo npm install a.sh src/b.rs'],
    ['a manager subcommand that is not install', 'npm exec install a.rs src/b.rs'],
    ['an installing wrapper', 'fakeroot install a.rs src/b.rs'],
  ];
  for (const [name, command] of blindOpeners) ok(`ambiguous quoting: source gate blocks install after ${name}`, src(AMBIGUOUS + command) === BLOCK);
  const ambiguousBlocks = [
    ['an assignment value', 'FOO=npm install a.sh src/b.rs'],
    ['a wrapper flag value', 'sudo -u npm install a.sh src/b.rs'],
    ['sudo before install', 'sudo install a.rs src/b.rs'],
  ];
  for (const [name, command] of ambiguousBlocks) ok(`ambiguous quoting: source gate blocks a manager named as ${name}`, src(AMBIGUOUS + command) === BLOCK);
  const hiddenRunners = [
    ['a wrapper option value taken as ssh', 'sudo -u ssh install a.rs src/b.rs'],
    ['a wrapper option value taken as su', 'sudo -u su install -c a.rs src/b.rs'],
    ['an install behind an owner after a fake ssh runner', 'sudo -u ssh flock npm install a.rs src/b.rs'],
  ];
  for (const [name, command] of hiddenRunners) ok(`ambiguous quoting: source gate blocks install hidden by ${name}`, src(AMBIGUOUS + command) === BLOCK);
  ok('ambiguous quoting: source gate blocks a shell body install', src(`${AMBIGUOUS}sh -c install a.sh src/b.rs`) === BLOCK);
  ok('ambiguous quoting: source gate blocks a build tool install redirected', src(`${AMBIGUOUS}ninja -C build install > src/b.rs`) === BLOCK);
  ok('ambiguous quoting: source gate blocks a coreutils install', src(`${AMBIGUOUS}install a.sh src/b.rs`) === BLOCK);
  ok('ambiguous quoting: a redirect target named like a manager owns no install (KIT-T1528)', ['<npm', '< npm', '<<<npm', '<&npm', '>npm'].every((lead) => src(`${AMBIGUOUS}${lead} install a.sh src/b.rs`) === BLOCK));
  ok('ambiguous quoting: source gate blocks install after an npm segment', src(`${AMBIGUOUS}npm -v && install a.sh src/b.rs`) === BLOCK);
  // A container's command string read as one segment: its own `install` still blocks, and so does its `rm` beside `--rm`.
  const bodies = [
    ['install in a container shell body piped to a reader', 'W=$(pwd) && docker run --rm node sh -c "npm -v && install a.sh src/b.rs | tail -5"'],
    ['rm in a container shell body beside --rm', 'W=$(pwd) && docker run --rm node sh -c "rm src/b.rs | tail -5"'],
    ['rm piped into a shell beside --rm', 'W=$(pwd) && docker run --rm node true; echo "rm src/b.rs" | sh'],
  ];
  for (const [name, command] of bodies) ok(`source gate blocks ${name}`, src(command) === BLOCK);
} finally {
  finish();
}

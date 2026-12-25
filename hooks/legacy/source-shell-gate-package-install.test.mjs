#!/usr/bin/env node
// source-shell-gate-package-install.test.mjs — an `install` that is an argument of another command (a package manager's
// subcommand, a build tool's target), alone or inside a container's `sh -c "..."`, writes no file by hand and passes
// (KIT-T1446, KIT-T1521). What still blocks is in source-shell-gate-package-install-blocks.test.mjs.
// Run: node hooks/source-shell-gate-package-install.test.mjs

import { AMBIGUOUS, PASS, wrappedHarness } from '../source-shell-gate-wrapped-harness.mjs';

const { ok, src, finish } = wrappedHarness('source-shell-gate-package-install');

try {
  const reported = 'W=$(pwd -W) && for a in clinical-rx skini-inc; do MSYS_NO_PATHCONV=1 docker run --rm -v "$W/$a:/app" -w /app node:22-alpine sh -c "npm -v && npm install next@^16.4.6 --package-lock-only --no-audit --no-fund 2>&1 | tail -5"; done; git diff --stat -- clinical-rx skini-inc';
  const passes = [
    ['the reported docker npm install', reported],
    ['npm install of a versioned spec', 'npm install next@^16.4.6 --package-lock-only'],
    ['npm install with an fd-dup into a pipe', 'npm install next@^16.4.6 2>&1 | tail -5'],
    ['npm with options before install', 'npm --prefix app --no-audit install next@^16.4.6'],
    ['npm.cmd install', 'npm.cmd install left-pad@1'],
    ['a container sh -c npm install', 'docker run --rm node sh -c "npm i x && npm install next@16"'],
    ['pnpm install', 'pnpm install'],
    ['cargo install', 'cargo install ripgrep'],
    ['pip install', 'pip install requests'],
    ['the reported python -m pip install into a scratch folder', 'python -m pip install --target target/scratch xlrd'],
    ['python3 -m pip install', 'python3 -m pip install xlrd'],
    ['py -m pip install with an option before the module', 'py -I -m pip install --target target/scratch xlrd'],
    ['python.exe -m pip install behind sudo', 'sudo python.exe -m pip install --user xlrd'],
    ['python -m pip with a manager option before install', 'python -m pip --retries 2 install xlrd'],
    ['python -m uv pip install', 'python -m uv pip install xlrd'],
    ['sudo apt-get install', 'sudo apt-get -y install foo'],
    ['an npm install past wrappers', 'sudo -E env CI=1 npm install next@16'],
    ['an npm install past an assignment', 'CI=1 npm install next@16'],
    ['an npm install in a substitution', 'echo "$(npm install next@16)"'],
    ['an ssh npm install','ssh host "cd app && npm install next@16"'],
    ['rustup toolchain install of a version', 'rustup toolchain install 1.95.0'],
    ['rustup toolchain install with options', 'rustup toolchain install 1.95.0 --profile minimal -c clippy'],
    ['cargo install with a flag', 'cargo install --locked x'],
    ['apt-get install with a flag', 'apt-get install -y x'],
    ['the reported wsl rustup install', "wsl.exe -d Ubuntu -- bash -c 'rustup toolchain install 1.95.0 --profile minimal -c clippy > /root/rustup.log 2>&1; cat /root/rustup.log'"],
  ];
  const argumentInstalls = [
    ['ninja install target', 'ninja -C build install'],
    ['meson install', 'meson install -C build'],
    ['make install', 'make install'],
    ['make install with a prefix variable', 'make -C build install DESTDIR=out'],
    ['cmake --install', 'cmake --install build'],
    ['cmake --build with the install target', 'cmake --build build --config Release --target install'],
    ['make with a job count and a directory', 'make -j4 -C build install'],
    ['ninja with a job count', 'ninja -C build -j 4 install'],
    ['npm with an attached option value', 'npm --prefix=app install x@1'],
    ['go install', 'go install ./cmd/tool@latest'],
    ['pip install', 'pip install -r requirements.txt'],
    ['gem install', 'gem install bundler'],
    ['brew install', 'brew install ripgrep'],
    ['dotnet tool install', 'dotnet tool install -g dotnet-ef'],
    ['a build tool install behind sudo', 'sudo ninja -C build install'],
    ['a build tool install in a chain', 'ninja -C build && ninja -C build install'],
    ['a build tool install in a container shell body', 'docker run img sh -c "ninja -C build install"'],
    ['make install behind fakeroot', 'fakeroot make install'],
    ['an npm install behind a chroot directory', 'chroot /newroot npm install next@16'],
    ['an npm install behind a flock file', 'flock /tmp/lock npm install next@16'],
    ['an apt-get install behind taskset options', 'taskset -c 0 apt-get install -y x'],
    ['an npm install behind wsl', 'wsl -d Ubuntu -- npm install next@16'],
    ['a go install after an assignment of a substitution', 'X=$(pwd) go install ./cmd/tool@latest'],
  ];
  for (const [name, command] of [...passes, ...argumentInstalls]) ok(`source gate passes ${name}`, src(command) === PASS);
  ok('ambiguous quoting: source gate passes npm install', src(`${AMBIGUOUS}npm install next@^16.4.6 2>&1 | tail -5`) === PASS);
  for (const [name, command] of argumentInstalls) ok(`ambiguous quoting: source gate passes ${name}`, src(AMBIGUOUS + command) === PASS);
} finally {
  finish();
}

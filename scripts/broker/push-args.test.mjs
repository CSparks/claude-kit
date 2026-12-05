// push-args.mjs — which git calls the push gate takes (KIT-T1766), and the shell text that wires it into a run.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { parsePushArgs } from './push-args.mjs';
import { withPushGate } from './push-gate.mjs';

test('a plain push reads its remote and refspec; -C and -c before push are skipped', () => {
  assert.deepEqual(parsePushArgs(['push', 'origin', 'main']), { dirs: [], remote: 'origin', refspecs: ['main'] });
  assert.deepEqual(parsePushArgs(['-C', 'rapid-game', '-c', 'x.y=1', 'push', '-u', 'origin', 'HEAD:main']), { dirs: ['rapid-game'], remote: 'origin', refspecs: ['HEAD:main'] });
  assert.deepEqual(parsePushArgs(['push']), { dirs: [], remote: null, refspecs: [] });
});

test('a push option value is not taken for the remote', () => {
  assert.deepEqual(parsePushArgs(['push', '-o', 'ci.skip', 'origin', 'main']), { dirs: [], remote: 'origin', refspecs: ['main'] });
});

test('calls that are not one plain branch push are left alone', () => {
  for (const argv of [['status'], ['commit', '-m', 'push'], ['push', '--no-verify', 'origin', 'main'], ['push', '-n', 'origin'], ['push', '--dry-run'], ['push', '-fd', 'origin', 'x'], ['push', '--delete', 'origin', 'x'], ['push', '--all'], ['push', '--tags'], ['push', '--mirror']]) {
    assert.equal(parsePushArgs(argv), null, argv.join(' '));
  }
});

test('only a command that names git push gets the wrapper, and the wrapper names this run\'s node and the gate script', () => {
  assert.equal(withPushGate('cargo test --workspace'), 'cargo test --workspace');
  assert.equal(withPushGate('git status'), 'git status');
  const wrapped = withPushGate('cd rapid-game && git push origin main 2>&1', { node: 'C:\\Program Files\\nodejs\\node.exe', script: 'D:\\kit\\push-gate.mjs' });
  assert.match(wrapped, /^git\(\) \{ case " \$\* " in \*" push "\*\) 'C:\/Program Files\/nodejs\/node\.exe' 'D:\/kit\/push-gate\.mjs' "\$@" \|\| return \$\?;; esac; command git "\$@"; \}\ncd rapid-game && git push origin main 2>&1$/);
});

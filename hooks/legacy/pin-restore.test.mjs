// pin-restore (KIT-T1979): a pin bump that adds back an input binding the framework range removed is refused while a
// standing decision of the game names that input, until the message carries [restore-checked: <decision id> <why>].
// Run: node hooks/pin-restore.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { adopted, cleanup, git, hook, identify, reporter, repo, tmpDir } from '../test-harness.mjs';

const { ok, done } = reporter('pin-restore');
const MSG = 'implements KIT-T1979';
const F12_DEFAULT = 'pub fn capture(keys: &Keys) -> bool { keys.just_pressed(KeyCode::F12) }\n';
const NO_DEFAULT = 'pub fn capture(_keys: &Keys) -> bool { false }\n';
const UNBOUND = 'pub fn editor(config: &mut Config) {\n    config.open();\n}\n';
const bound = (key) => `pub fn editor(config: &mut Config) {\n    config.key = Some(KeyCode::${key});\n    config.open();\n}\n`;
const decision = (extra) => `---\nid: ST-D216\ntitle: The editor is its own program, no F12 launch\n${extra}---\n\nNo F12 launch from the game.\n`;

try {
  const env = { CLAUDE_KIT_TURN_STATE: tmpDir('restore-state-'), CLAUDE_KIT_HOLDERS_DIR: tmpDir('restore-holders-') };
  const bare = tmpDir('restore-bare-');
  git(['init', '-q', '--bare', '-b', 'main'], bare);
  const seed = identify(repo());
  writeFileSync(join(seed, 'capture.rs'), F12_DEFAULT);
  git(['add', '--', 'capture.rs'], seed);
  git(['commit', '-q', '-m', 'seed'], seed);
  git(['push', '-q', bare, 'HEAD:main'], seed);

  const game = identify(adopted(false));
  const decisionFile = join(game, '.ai', 'decisions', 'ST-D216-editor.md');
  mkdirSync(join(game, '.ai', 'decisions'), { recursive: true });
  writeFileSync(decisionFile, decision(''));
  writeFileSync(join(game, '.ai', 'config.yml'), 'uat:\n  default: none\n');
  writeFileSync(join(game, 'editor.rs'), UNBOUND);
  git(['-c', 'protocol.file.allow=always', 'submodule', 'add', '-q', bare, 'framework'], game);
  git(['add', '--', 'editor.rs', '.ai'], game);
  git(['commit', '-q', '-m', 'the game'], game);
  const framework = identify(join(game, 'framework'));

  writeFileSync(join(framework, 'capture.rs'), NO_DEFAULT);
  git(['commit', '-q', '-am', 'drop the capture default'], framework);
  const pin = git(['rev-parse', 'HEAD'], framework).trim().slice(0, 8);
  const commit = (command) => hook('commit-gate.mjs', { session_id: 'R1', tool_name: 'Bash', tool_input: { command } }, game, env);
  const bump = (tag = '') => commit(`git add -- framework editor.rs && git commit -m "Pin framework ${pin}: ${MSG}${tag}" -- framework editor.rs`);

  writeFileSync(join(game, 'editor.rs'), bound('F12'));
  const refused = bump();
  ok('a pin bump re-binding a removed framework key is refused', refused.code === 2 && /id: pin-restore/.test(refused.out));
  ok('the refusal names the binding, the decision and how to read it', refused.out.includes('KeyCode::F12') && refused.out.includes('q show ST-D216'));
  ok('a tag naming the decision passes', bump(' [restore-checked: ST-D216 the game keeps this key by name]').code === 0);
  ok('a tag naming no listed decision is still refused', bump(' [restore-checked: looked at it]').code === 2);

  git(['add', '--', 'framework', 'editor.rs'], game);
  const staged = commit(`git commit -m "Pin framework ${pin}: ${MSG}"`);
  ok('the same change already staged is refused', staged.code === 2 && /id: pin-restore/.test(staged.out));
  git(['reset', '-q', '--', 'framework', 'editor.rs'], game);

  writeFileSync(decisionFile, decision('status: superseded\n'));
  ok('a superseded decision does not hold the bump', bump().code === 0);
  writeFileSync(decisionFile, decision(''));

  writeFileSync(join(game, 'editor.rs'), bound('F9'));
  ok('a binding the framework range did not remove passes', bump().code === 0);

  writeFileSync(join(game, 'editor.rs'), UNBOUND);
  ok('a pin bump with no binding passes', commit(`git add -- framework && git commit -m "Pin framework ${pin}: ${MSG}" -- framework`).code === 0);

  writeFileSync(join(game, 'editor.rs'), bound('F12'));
  ok('the binding in a commit that moves no pointer is not judged here', commit(`git add -- editor.rs && git commit -m "editor: ${MSG}" -- editor.rs`).code === 0);

  git(['add', '--', 'editor.rs'], game);
  git(['commit', '-q', '-m', 'bound before the bump'], game);
  writeFileSync(join(game, 'editor.rs'), bound('F12').replace('    config.open();\n', '') + '// moved\nfn again(c: &mut Config) { c.open(); }\n');
  ok('a binding the game already had passes', bump().code === 0);
} finally {
  cleanup();
  done();
}

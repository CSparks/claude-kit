#!/usr/bin/env node
// crate-test-maps.test.mjs — the map generator writes outside the framework checkout, through the checkout's own derivation
// (KIT-T2025). Run: node scripts/crate-test-maps.test.mjs

import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { cleanup, reporter, tmpDir } from '../hooks/test-harness.mjs';
import { generateMaps } from './crate-test-maps.mjs';

const { ok, done } = reporter('crate-test-maps');
const DERIVER = 'export const mapFor = (dir) => JSON.stringify({ covers: { "src/a.rs": ["src/a_tests.rs"] }, extra: {} }) + "\\n";\n';

try {
  const framework = tmpDir('kit-maps-fw-');
  const put = (rel, text) => {
    mkdirSync(dirname(join(framework, rel)), { recursive: true });
    writeFileSync(join(framework, rel), text);
  };
  put('scripts/gate/crate-map.mjs', DERIVER);
  for (const name of ['one', 'two']) {
    put(`rust/ui/${name}/Cargo.toml`, '[package]\nname = "c"\n');
    put(`rust/ui/${name}/src/a.rs`, 'pub fn a() {}\n');
    put(`rust/ui/${name}/src/b.rs`, 'pub fn b() {}\n');
  }
  put('rust/ui/two/test-map.json', '{}\n');
  put('rust/ui/one/target/debug/Cargo.toml', '');

  const out = tmpDir('kit-maps-out-');
  const before = readdirSync(framework, { recursive: true }).length;
  const rows = await generateMaps({ framework, out });
  ok('a crate without a map gets one', rows.length === 1 && rows[0].crate === 'rust/ui/one');
  ok('the map lands outside the checkout under the crate path', existsSync(join(out, 'rust/ui/one/test-map.json')));
  ok('the map text is the checkout derivation', JSON.parse(readFileSync(join(out, 'rust/ui/one/test-map.json'), 'utf8')).covers['src/a.rs'][0] === 'src/a_tests.rs');
  ok('the row counts sources and mapped files', rows[0].sources === 2 && rows[0].covered === 1);
  ok('nothing is written inside the framework checkout', readdirSync(framework, { recursive: true }).length === before);
  ok('--all covers a crate that has a map', (await generateMaps({ framework, out, all: true })).length === 2);
  ok('a named crate dir is mapped whatever it holds', (await generateMaps({ framework, out, crates: [join(framework, 'rust/ui/two')] })).length === 1);
  const refused = await generateMaps({ framework, out: join(framework, 'maps') }).then(() => '', (e) => e.message);
  ok('an output folder inside the checkout is refused', /inside the framework checkout/.test(refused));
  ok('a checkout with no crate-map script is refused', await generateMaps({ framework: tmpDir('kit-maps-empty-'), out }).then(() => false, (e) => /no crate-map script/.test(e.message)));
} finally {
  cleanup();
}
done();

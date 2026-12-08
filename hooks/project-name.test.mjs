// project-name (KIT-D186): a project is called by its proper name, never its letter code; a folder that says nothing gives way
// to the one above it; two projects with one name are told apart. Run: node hooks/project-name.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { reporter, tmpDir } from './test-harness.mjs';
import { meaningfulFolder, projectNameFor, properName, properNames, readableName } from './lib/project-name.mjs';

const { ok, done } = reporter('project-name');

try {
  ok('readable: dashes and underscores become spaces, words start in capitals', readableName('road-generator') === 'Road Generator' && readableName('stiletto-2349') === 'Stiletto 2349' && readableName('hustle_or_die') === 'Hustle Or Die');
  const llm = join(tmpDir('pn-'), 'chris-llm', 'src');
  mkdirSync(llm, { recursive: true });
  ok('folder: "src" gives way to the folder above it', meaningfulFolder(llm) === 'chris-llm' && meaningfulFolder(join(llm, '..')) === 'chris-llm');
  ok('session folder: the registered project that contains it, else the nearest meaningful folder', projectNameFor(join(llm, 'deep'), { projects: { 'my-llm': join(llm, '..') } }) === 'my-llm' && projectNameFor(llm, { projects: {} }) === 'chris-llm');

  const store = (root, config) => {
    mkdirSync(join(root, '.ai'), { recursive: true });
    writeFileSync(join(root, '.ai', 'config.yml'), config);
    return join(root, '.ai');
  };
  const parent = tmpDir('pn-projects-');
  const mk = (folder, config = 'ids:\n  key: "ZZZ"\n', readme) => {
    const root = join(parent, folder);
    const aiDir = store(root, config);
    if (readme) writeFileSync(join(root, 'README.md'), readme);
    return { key: 'ZZZ', name: folder, root, aiDir };
  };
  ok('name: the folder made readable, with no display_name and no README', properName(mk('road-generator')) === 'Road Generator');
  ok('name: display_name in config.yml wins', properName(mk('x-y', 'display_name: "Hustle or Die"\nids:\n  key: "H"\n')) === 'Hustle or Die');
  ok('name: a README title that spells the folder\'s letters keeps its own spelling', properName(mk('jollys-vinyl', undefined, "# Jolly's Vinyl\n")) === "Jolly's Vinyl" && properName(mk('groovegrid', undefined, '# GrooveGrid\n')) === 'GrooveGrid');
  ok('name: a README tagline, an all-capitals title or a lowercase repeat of the folder never replaces the readable folder name', properName(mk('stiletto-2349', undefined, '# STILETTO-2349\n')) === 'Stiletto 2349' && properName(mk('hustle-or-die', undefined, '# GTA 7 - Guns\n')) === 'Hustle Or Die' && properName(mk('fountain-previz', undefined, '# fountain-previz\n')) === 'Fountain Previz');
  ok('name: a README title followed by a tagline gives the title before the tagline when it spells the folder', properName(mk('autoaudit', undefined, '# AutoAudit - Dealership Compliance Monitoring\n')) === 'AutoAudit');
  ok('name: an abbreviation keeps its capitals and a short two-letter word does not', readableName('llm') === 'LLM' && readableName('client-rx-clinical') === 'Client Rx Clinical');
  ok('name: a project in a central notebook (no repo) is named from its folder', properName({ name: 'asset-forge', root: null, aiDir: store(join(parent, 'central-asset'), 'ids:\n  key: "AF"\n') }) === 'Asset Forge');

  const a = { ...mk('one-yard'), key: 'A1' };
  const b = { ...mk('one-yard'), key: 'A2', root: join(tmpDir('pn-other-'), 'one-yard') };
  mkdirSync(join(b.root, '.ai'), { recursive: true });
  const names = properNames([a, b]);
  ok('names: two projects with one name are told apart by their parent folder, and no name equals a code', names.get('A1') !== names.get('A2') && [...names.values()].every((n) => !/^[A-Z0-9]{1,5}$/.test(n)));
} finally {
  done();
}

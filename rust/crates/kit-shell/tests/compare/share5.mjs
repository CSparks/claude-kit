// Share 5 of kit-shell: the functions compared, each answering one case string.

import { pathToFileURL } from 'node:url';
import path from 'node:path';

const repo = path.resolve(import.meta.dirname, '../../../../..');
const lib = (name) => import(pathToFileURL(path.join(repo, `hooks/lib/${name}.mjs`)).href);

const { identicalRenameTargets } = await lib('identical-renames');

export default {
  identicalRenameTargets: (s) => [...identicalRenameTargets(s.replaceAll('\n', '\0'))],
};

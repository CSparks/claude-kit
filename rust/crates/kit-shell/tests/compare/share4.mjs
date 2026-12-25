// Share 4 of kit-shell (git calls): the functions compared, each answering one case string. The pairs where Rust is
// meant to answer otherwise are listed in differences_share4.json.

import path from 'node:path';
import { pathToFileURL } from 'node:url';

const repo = path.resolve(import.meta.dirname, '../../../../..');
const lib = (name) => import(pathToFileURL(path.join(repo, `hooks/lib/${name}.mjs`)).href);

const { gitCalls, commitCall } = await lib('git-calls');

const SHELLS = ['', 'bash', 'powershell'];
const each = (fn) => SHELLS.map(fn);
const call = (found) => found && {
  sub: found.sub, args: found.args, options: found.options, dir: found.dir,
  explicitDir: Boolean(found.explicitDir), unparsed: Boolean(found.unparsed),
};

export default {
  gitCalls: (s) => each((shell) => gitCalls(s, { shell, cwd: repo }).map(call)),
  commitCall: (s) => each((shell) => call(commitCall(s, { shell, cwd: repo }))),
};

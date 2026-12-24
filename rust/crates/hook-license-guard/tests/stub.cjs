// Preloaded into the JavaScript hook by tests/parity.rs: answers `npm view` and the crates.io request from
// LICENSE_STUB, so no registry is reached.
const childProcess = require('node:child_process');
const https = require('node:https');
const { EventEmitter } = require('node:events');

const table = JSON.parse(process.env.LICENSE_STUB);
const real = childProcess.execFileSync;
childProcess.execFileSync = (file, args, options) => {
  if (file !== 'npm') return real(file, args, options);
  if (!(args[1] in table.npm)) throw new Error('lookup failed');
  return table.npm[args[1]];
};
require('node:module').syncBuiltinESMExports();

https.get = (url, options, onResponse) => {
  const name = decodeURIComponent(url.split('/').pop());
  const response = new EventEmitter();
  process.nextTick(() => {
    onResponse(response);
    response.emit('data', table.crates[name] ?? '{"errors":[]}');
    response.emit('end');
  });
  return new EventEmitter();
};

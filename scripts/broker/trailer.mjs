// trailer.mjs — the `Broker-Gate:` trailer a landing commit carries (KIT-T472): the ticket
// evidence floor (KIT-T061) cites it. It names the job whose result JSON holds the logs, what
// ran, whether the full suite still owes a run, and the train it was built in.
//
// `gateTrailer(job, commands, { reused, selection, train, note })` → one trailer line; train = { id, size }.

const PASSED = (c) => c.exit === 0;

export function gateTrailer(job, commands, { reused = null, selection = null, train = null, note = null } = {}) {
  const ran = `${commands.filter(PASSED).length}/${commands.length} commands green`;
  const from = reused ? `, reused check ${reused.job}` : '';
  const built = train ? `, one build with ${train.size - 1} other patch(es) in ${train.id}` : '';
  const none = selection?.notCompiled;
  const checked = selection?.check ? `${none || `compile check (${selection.check})`}${selection.explicit ? " and the job's own commands" : ', no tests'}, full suite only on approval` : null;
  const affected = selection?.reasons ? `${selection.explicit ? "the job's own commands" : 'affected gate'}, full suite on the cadence${none ? `; ${none}` : ''}` : null;
  const said = checked || affected || none;
  const scope = said ? `; ${said}` : '';
  const why = note ? `; ${note}` : '';
  return `Broker-Gate: ${job.id} ${ran}${from}${built}${scope}${why} (target/broker/results/${job.id}.json)`;
}

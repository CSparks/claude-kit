// Asks the hook service, or has its program answer the one event when no service can.
//
//   ask($, payload, signal) -> { answer: { status, stdout, stderr }, notices }    what the event's hook lines would have ended with
//
// A slow service is waited for. A dead one is started again by one event of the whole machine; the others wait for it. An event
// that still reaches none starts one program, never more, which counts itself (rust/crates/hook-service/src/once.rs). `ask`
// throws only when that program gave no answer either, a gate refuses then, and at once when `signal` aborts. The service that
// judges a tool call is told of that stop, so that an edit which waits for a build there ends its wait and claims nothing.

import { opened } from './proof.js'
import { sessionEnv } from './session-env.js'

const DIR_NAME = 'claude-kit-hook-service'
const HEALTH = '/health'
const HTTP_OK = 200
/** The service is ending: another one has its lease or is about to. */
const LEAVING = 503
/** Above the longest limit of a hook: the service ends its own checks before this. */
const SERVICE_WAIT_MS = 300_000
/** For all the services one event asks. With the program after them it stays below the 20 minutes Claude Code gives a hook. */
const MOST_WAIT_MS = 600_000
/** A dead service is known at once, as its port takes no connection; this one is for a machine under load. */
const HEALTH_WAIT_MS = 30_000
/** A sleep counts against the 10 s a hook has, a request does not. */
const START_WAIT_MS = 7_000
const LOOK_EVERY_MS = 100
/** Who took the start in hand is given up after this. */
const CLAIM_MS = 60_000
/** Services one event may ask in turn: the one it knew, its successor and one more. */
const MOST_SERVICES = 3
const MOST_CALLS_KEPT = 1_000

/** The service that saw the start of a call, by the call's id: only that one can compare the end with it. */
const startedWith = new Map()
/** What each session was told. */
const told = new Set()

class Unanswered extends Error {
  /** `isGone`: nobody serves there, so another service is looked for. */
  constructor(why, isGone) {
    super(why)
    this.isGone = isGone
  }
}

async function kitHome($) {
  return (await $.env.get('CLAUDE_HOME')) || `${(await $.env.get('USERPROFILE')) || (await $.env.get('HOME'))}/.claude`
}

/** The service's folder, as rust/crates/hook-service/src/lease.rs finds it. */
export async function serviceDir($) {
  return (await $.env.get('CLAUDE_KIT_HOOK_SERVICE_DIR')) || `${await kitHome($)}/${DIR_NAME}`
}

/** The folder of this session's service. One that runs a working checkout has its own: neither serves the other's sessions. */
async function placeOf($) {
  const shared = await serviceDir($)
  const isLive = (await $.env.get('CLAUDE_KIT_LIVE')) === '1'
  return { shared, isLive, dir: isLive ? `${shared}/checkout-${$.plugin.root.replace(/[^A-Za-z0-9]+/g, '-')}` : shared }
}

async function programIn($, root) {
  for (const name of ['hook-service.exe', 'hook-service']) {
    if (await $.fs.exists(`${root}/bin/${name}`)) return `${root}/bin/${name}`
  }
  return undefined
}

/** The command of the program: of the published copy, or of this plugin's folder while its working tree is live. */
async function command($, { isLive }) {
  const named = await $.env.get('CLAUDE_KIT_HOOK_SERVICE_PROGRAM')
  const runtime = (await $.env.get('CLAUDE_KIT_RUNTIME')) || `${await kitHome($)}/claude-kit-runtime`
  const current = isLive ? undefined : await $.fs.stat(`${runtime}/current`, { resolve: true }).catch(() => undefined)
  for (const root of [current?.realPath, $.plugin.root].filter(Boolean)) {
    const program = named || (await programIn($, root))
    if (program) return [program, '--root', root]
  }
  throw new Error('no kit folder holds the hook service')
}

async function run($, place, mode, options) {
  const env = { ...(await $.process.hookEnv()), CLAUDE_KIT_HOOK_SERVICE_DIR: place.dir }
  return $.process.run([...(await command($, place)), mode], { ...options, env, timeoutMs: SERVICE_WAIT_MS })
}

/** The lease, undefined when there is none or it is damaged: the service started next replaces it. */
async function leaseOf($, { dir }) {
  const lease = await $.fs.read(`${dir}/service.json`).then(JSON.parse).catch(() => undefined)
  return Number.isInteger(lease?.port) && lease.token && typeof lease.token === 'string' ? lease : undefined
}

/** One proved answer of the service the lease names, waited for until `until` at the longest. */
async function request($, lease, path, { headers = {}, timeoutMs, ...options }, until = Infinity) {
  const nonce = crypto.randomUUID()
  const left = until - (await $.clock.now())
  if (left <= 0) throw new Unanswered('the hook service took too long', false)
  const asked = $.http.fetch(`http://127.0.0.1:${lease.port}${path}`, { ...options, timeoutMs: Math.min(timeoutMs, left), headers: { ...headers, 'x-kit-nonce': nonce } })
  const { status, text } = await asked.catch(async error => {
    // One that proved itself just now and is slow with an event is there still: no other is started beside it.
    const isSlow = path !== HEALTH && (await $.clock.now()) >= until - left + Math.min(timeoutMs, left)
    throw new Unanswered(`no answer: ${error?.message ?? error}`, !isSlow)
  })
  if (status !== HTTP_OK) throw new Unanswered(`the hook service answered ${status}`, status === LEAVING)
  return opened(lease.token, nonce, text).catch(error => { throw new Unanswered(error.message, true) })
}

async function isWell($, lease, until) {
  return request($, lease, HEALTH, { method: 'GET', timeoutMs: HEALTH_WAIT_MS }, until)
}

/** Nobody waits for the call `id` any more. A service that does not know the request answers 404 and judges the call to its end. */
async function tellStopped($, lease, id) {
  await $.http.fetch(`http://127.0.0.1:${lease.port}/cancel/${encodeURIComponent(id)}`, {
    method: 'POST',
    headers: { 'x-kit-token': lease.token, 'x-kit-nonce': crypto.randomUUID() },
    timeoutMs: HEALTH_WAIT_MS,
  })
}

async function askService($, lease, event, body, until, signal) {
  // The port may be another program's by now: the token and the event go out once it has proved itself.
  await isWell($, lease, until)
  goesOn(signal)
  const id = event === 'PreToolUse' && body.payload.tool_use_id
  let isOpen = true
  signal?.addEventListener('abort', () => {
    if (isOpen && id) void tellStopped($, lease, id).catch(() => undefined)
  }, { once: true })
  const answer = await request($, lease, `/event/${event}`, {
    method: 'POST',
    headers: { 'x-kit-token': lease.token, 'content-type': 'application/json' },
    body: JSON.stringify(body),
    timeoutMs: SERVICE_WAIT_MS,
  }, until).finally(() => { isOpen = false })
  if (!Number.isInteger(answer.status)) throw new Unanswered('the hook service gave no status', false)
  return answer
}

/**
 * Takes the start in hand, for the whole machine: `{ isMine, age }`. The service removes the claim once it serves. A claim that
 * can be neither made nor removed has no end of its age: nobody waits for it, and the program judges.
 */
async function claimStart($, { dir }) {
  const file = `${dir}/start.claim`
  const take = async () => (await $.fs.write(file, '', { ifVersion: 0 }).catch(() => ({ isBroken: true })))
  const ageOf = held => (held ? $.clock.now().then(now => Math.abs(now - held.mtimeMs)) : 0)
  const first = await take()
  if (first.isSet) return { isMine: true }
  const held = await $.fs.stat(file).catch(() => undefined)
  const age = held || !first.isBroken ? await ageOf(held) : Infinity
  if (!held || age < CLAIM_MS) return { isMine: false, age }
  await $.fs.remove(file, { ifVersion: held.version }).catch(() => undefined)
  if ((await take()).isSet) return { isMine: true }
  const now = await $.fs.stat(file).catch(() => undefined)
  return { isMine: false, age: now?.version === held.version ? Infinity : await ageOf(now) }
}

/** Another lease than the one of `failed`, as soon as there is one; or `{ start: true }` when this event is to start it. */
async function successor($, place, failed, waited, signal) {
  const other = async () => {
    const lease = await leaseOf($, place)
    return lease && lease.token !== failed?.token ? { lease } : undefined
  }
  for (;;) {
    const found = await other()
    if (found) return found
    const claim = await claimStart($, place)
    if (claim.isMine) {
      // A service that came up between the look and the claim had removed the claim before.
      const late = await other()
      if (late || signal?.aborted) await $.fs.remove(`${place.dir}/start.claim`).catch(() => undefined)
      return late ?? { start: true }
    }
    const now = await $.clock.now()
    waited.until ??= now + START_WAIT_MS
    if (claim.age > START_WAIT_MS || now >= waited.until) return {}
    await $.clock.sleep(LOOK_EVERY_MS, { signal })
  }
}

/** Starts the service, unless one answers or another session is starting it. */
export async function startService($) {
  const place = await placeOf($)
  if (await $.fs.exists(`${place.shared}/off`)) return
  const lease = await leaseOf($, place)
  if (lease && (await isWell($, lease).then(() => true, () => false))) return
  if ((await claimStart($, place)).isMine) await run($, place, '--start')
}

async function askProgram($, place, body, why, start) {
  const ran = await run($, place, '--answer', { stdin: JSON.stringify({ ...body, why, start }) })
  if (ran.exitCode !== 0) throw new Error(String(ran.stderr).trim() || `the program ended with ${ran.exitCode}`)
  return JSON.parse(ran.stdout)
}

/** Those of `texts` this session was not told before. */
function untold(session, texts) {
  const news = texts.filter(text => text && !told.has(`${session} ${text}`))
  news.forEach(text => told.add(`${session} ${text}`))
  return news
}

const STILL = 'The checks still run, by the ticket database as it stands: without a service only `t`, `cap` and `q` refresh it.'
const SWITCHED_OFF = `hook service: switched off by its \`off\` file, so each event starts a program of its own. ${STILL}`
const withoutService = ({ dir }) =>
  `hook service: none answers, so each event starts a program of its own until one does. ${STILL} Why is in ${dir}/fallbacks.jsonl; if this repeats, report it as a kit bug.`

/** The lease to ask first. The end of a call goes where its start went. */
async function firstLease($, place, { hook_event_name, tool_use_id }) {
  const known = hook_event_name.startsWith('PostToolUse') ? startedWith.get(tool_use_id) : undefined
  if (known) startedWith.delete(tool_use_id)
  return known ?? leaseOf($, place)
}

function keepStart({ hook_event_name, tool_use_id }, lease) {
  if (hook_event_name !== 'PreToolUse' || !tool_use_id) return
  if (startedWith.size >= MOST_CALLS_KEPT) startedWith.clear()
  startedWith.set(tool_use_id, lease)
}

const stopped = () => new Error('the turn was stopped')

function goesOn(signal) {
  if (signal?.aborted) throw stopped()
}

/** `work`, or a rejection as soon as `signal` aborts: a request cannot be taken back, but nobody waits for it. */
function unlessStopped(signal, work) {
  return new Promise((settle, fail) => {
    signal?.addEventListener('abort', () => fail(stopped()), { once: true })
    work.then(settle, fail)
  })
}

export async function ask($, payload, signal) {
  goesOn(signal)
  return unlessStopped(signal, answerTo($, payload, signal))
}

async function answerTo($, payload, signal) {
  const place = await placeOf($)
  const body = { payload, env: await sessionEnv($), cwd: payload.cwd }
  let next = {}
  let why = 'it is switched off'
  const isOff = await $.fs.exists(`${place.shared}/off`)
  if (!isOff) {
    why = 'there is no service'
    const waited = {}
    const until = (await $.clock.now()) + MOST_WAIT_MS
    next = { lease: await firstLease($, place, payload) }
    if (!next.lease && (await $.fs.exists(`${place.dir}/service.json`))) why = 'service.json is damaged'
    for (let asked = 0; asked < MOST_SERVICES; asked += 1) {
      const { lease } = next
      try {
        if (lease) {
          const answer = await askService($, lease, payload.hook_event_name, body, until, signal)
          keepStart(payload, lease)
          return { answer, notices: untold(payload.session_id, [lease.notice]) }
        }
      } catch (error) {
        why = String(error?.message ?? error)
        if (!error?.isGone) break
      }
      goesOn(signal)
      next = await successor($, place, lease, waited, signal).catch(error => {
        why = `no service could be looked for: ${error?.message ?? error}`
        return {}
      })
      if (!next.lease) break
    }
  }
  goesOn(signal)
  const answer = await askProgram($, place, body, why, Boolean(next.start))
  return { answer, notices: untold(payload.session_id, [isOff ? SWITCHED_OFF : withoutService(place), answer.notice]) }
}

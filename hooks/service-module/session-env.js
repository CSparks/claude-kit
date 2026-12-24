// The environment of this session, sent with every event: the service runs in another session's environment. `$.env.get` takes
// literal names only, so each name the Rust hooks read is written out; the module's test compares the list with the crates.
// An unset name is sent as null.

const READERS = {
  PATH: $ => $.env.get('PATH'),
  HOME: $ => $.env.get('HOME'),
  USERPROFILE: $ => $.env.get('USERPROFILE'),
  TEMP: $ => $.env.get('TEMP'),
  TMP: $ => $.env.get('TMP'),
  TMPDIR: $ => $.env.get('TMPDIR'),
  CDPATH: $ => $.env.get('CDPATH'),
  CLAUDE_CODE_TMPDIR: $ => $.env.get('CLAUDE_CODE_TMPDIR'),
  CLAUDE_CONFIG_DIR: $ => $.env.get('CLAUDE_CONFIG_DIR'),
  CLAUDE_HOME:$ => $.env.get('CLAUDE_HOME'),
  CLAUDE_KIT_ALLOW_FABLE: $ => $.env.get('CLAUDE_KIT_ALLOW_FABLE'),
  CLAUDE_KIT_ALLOW_LICENSE: $ => $.env.get('CLAUDE_KIT_ALLOW_LICENSE'),
  CLAUDE_KIT_BUG_STORE: $ => $.env.get('CLAUDE_KIT_BUG_STORE'),
  CLAUDE_KIT_BUILD_BUDGET_FILE: $ => $.env.get('CLAUDE_KIT_BUILD_BUDGET_FILE'),
  CLAUDE_KIT_BUILD_SLOT_DIR: $ => $.env.get('CLAUDE_KIT_BUILD_SLOT_DIR'),
  CLAUDE_KIT_BUILD_WRITER: $ => $.env.get('CLAUDE_KIT_BUILD_WRITER'),
  CLAUDE_KIT_CACHE_DIR: $ => $.env.get('CLAUDE_KIT_CACHE_DIR'),
  CLAUDE_KIT_CONTEXT7_LEDGER: $ => $.env.get('CLAUDE_KIT_CONTEXT7_LEDGER'),
  CLAUDE_KIT_DB: $ => $.env.get('CLAUDE_KIT_DB'),
  CLAUDE_KIT_DIFFICULTY_SINCE: $ => $.env.get('CLAUDE_KIT_DIFFICULTY_SINCE'),
  CLAUDE_KIT_GATE_DRY_RUN: $ => $.env.get('CLAUDE_KIT_GATE_DRY_RUN'),
  CLAUDE_KIT_HOLDERS_DIR: $ => $.env.get('CLAUDE_KIT_HOLDERS_DIR'),
  CLAUDE_KIT_HOOK_LIMIT_MS: $ => $.env.get('CLAUDE_KIT_HOOK_LIMIT_MS'),
  CLAUDE_KIT_LADDER_ROOT: $ => $.env.get('CLAUDE_KIT_LADDER_ROOT'),
  CLAUDE_KIT_LIVE: $ => $.env.get('CLAUDE_KIT_LIVE'),
  CLAUDE_KIT_NOW: $ => $.env.get('CLAUDE_KIT_NOW'),
  CLAUDE_KIT_PHYSICAL_CORES: $ => $.env.get('CLAUDE_KIT_PHYSICAL_CORES'),
  CLAUDE_KIT_REAP_STAMP_DIR: $ => $.env.get('CLAUDE_KIT_REAP_STAMP_DIR'),
  CLAUDE_KIT_REGISTRY: $ => $.env.get('CLAUDE_KIT_REGISTRY'),
  CLAUDE_KIT_RULES_APART: $ => $.env.get('CLAUDE_KIT_RULES_APART'),
  CLAUDE_KIT_RUNTIME: $ => $.env.get('CLAUDE_KIT_RUNTIME'),
  CLAUDE_KIT_SEARCH_LOG_DIR: $ => $.env.get('CLAUDE_KIT_SEARCH_LOG_DIR'),
  CLAUDE_KIT_SWEEP_HOME: $ => $.env.get('CLAUDE_KIT_SWEEP_HOME'),
  CLAUDE_KIT_SWEEP_SCHEDULED: $ => $.env.get('CLAUDE_KIT_SWEEP_SCHEDULED'),
  CLAUDE_KIT_TASKS_BASE: $ => $.env.get('CLAUDE_KIT_TASKS_BASE'),
  CLAUDE_KIT_TRANSCRIPTS_BASE: $ => $.env.get('CLAUDE_KIT_TRANSCRIPTS_BASE'),
  CLAUDE_KIT_TURN_STATE: $ => $.env.get('CLAUDE_KIT_TURN_STATE'),
  CLAUDE_KIT_UNBOUNDED_AI: $ => $.env.get('CLAUDE_KIT_UNBOUNDED_AI'),
  CLAUDE_KIT_WRITE_SETTLE_MS: $ => $.env.get('CLAUDE_KIT_WRITE_SETTLE_MS'),
  CODEX_HOME: $ => $.env.get('CODEX_HOME'),
  GIT_CEILING_DIRECTORIES: $ => $.env.get('GIT_CEILING_DIRECTORIES'),
  GIT_COMMON_DIR: $ => $.env.get('GIT_COMMON_DIR'),
  GIT_CONFIG_NOSYSTEM: $ => $.env.get('GIT_CONFIG_NOSYSTEM'),
  GIT_DIR: $ => $.env.get('GIT_DIR'),
  GIT_INDEX_FILE: $ => $.env.get('GIT_INDEX_FILE'),
  GIT_WORK_TREE: $ => $.env.get('GIT_WORK_TREE'),
  KIT_USER: $ => $.env.get('KIT_USER'),
  NODE_OPTIONS: $ => $.env.get('NODE_OPTIONS'),
}

/** The names a command hook gets from the harness itself. */
export const HARNESS_NAMES = ['CLAUDE_CODE_SESSION_ID', 'CLAUDE_PLUGIN_ROOT', 'CLAUDE_PROJECT_DIR']
export const SENT_NAMES = Object.keys(READERS)

export async function sessionEnv($) {
  const read = await Promise.all(Object.entries(READERS).map(async ([name, reader]) => [name, (await reader($)) ?? null]))
  return { ...Object.fromEntries(read), ...(await $.process.hookEnv()) }
}

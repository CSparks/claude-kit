// model-refresh-paths — where the weekly capability reassessment may write (KIT-T1089): the only [paths:] a
// [model-refresh: <date>] dispatch may declare to pass a stale capability table.
//   REFRESH_PREFIXES, REFRESH_FILES; refreshPathAllowed(p) -> bool; REFRESH_PATHS_TAG -> the paste-ready [paths:] tag

export const REFRESH_PREFIXES = ['research/', '.ai/decisions/'];
export const REFRESH_FILES = ['.ai/config.yml', '.ai/model-lineup.json'];

export const refreshPathAllowed = (p) => !p.split('/').includes('..') && (REFRESH_PREFIXES.some((prefix) => p.startsWith(prefix)) || REFRESH_FILES.includes(p));

export const REFRESH_PATHS_TAG = `[paths: ${[...REFRESH_PREFIXES, ...REFRESH_FILES].join(', ')}]`;

// The pinned project tabs: which projects come back as tabs after a refresh. Pins live in localStorage;
// the open tabs live in memory (TabsProvider).
// Best-effort: a disabled or throwing storage reads as "no pins" and never breaks the tab bar.

const PINNED_KEY = 'kit:pinned-project-tabs';

export function loadPinned(): string[] {
  try {
    const raw = localStorage.getItem(PINNED_KEY);
    const value: unknown = raw ? JSON.parse(raw) : [];
    return Array.isArray(value) ? value.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    return [];
  }
}

export function savePinned(keys: string[]): void {
  try {
    localStorage.setItem(PINNED_KEY, JSON.stringify(keys));
  } catch {
    /* storage unavailable — pins are best-effort */
  }
}

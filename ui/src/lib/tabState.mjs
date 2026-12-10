// Project-tab state: which project tabs are open and which are pinned. Pure transitions; the
// caller persists `pinned` and reads the route's active project. Pinned keys survive a refresh
// (initialTabs); unpinned tabs do not.

export function initialTabs(pinned) {
  const keys = [...new Set(pinned)];
  return { open: [...keys], pinned: [...keys] };
}

export function openTab(state, key) {
  if (state.open.includes(key)) return state;
  return { ...state, open: [...state.open, key] };
}

// A route naming a project that has no tab (a deep link) opens one.
export function withActive(state, activeKey) {
  return activeKey == null ? state : openTab(state, activeKey);
}

export function togglePin(state, key) {
  const pinned = state.pinned.includes(key) ? state.pinned.filter((k) => k !== key) : [...state.pinned, key];
  return openTab({ ...state, pinned }, key);
}

// Pinned tabs first, then unpinned, each in open order.
export function orderedTabs(state) {
  const pinned = state.open.filter((k) => state.pinned.includes(k));
  const rest = state.open.filter((k) => !state.pinned.includes(k));
  return [...pinned.map((key) => ({ key, pinned: true })), ...rest.map((key) => ({ key, pinned: false }))];
}

// Removes the tab from `open` only. `goTo`: undefined = stay; a key = the display-order neighbor
// (next, else previous); null = no tab left, go Home.
export function closeTab(state, key, activeKey) {
  if (!state.open.includes(key)) return { state, goTo: undefined };
  const order = orderedTabs(state).map((t) => t.key);
  const at = order.indexOf(key);
  const next = { ...state, open: state.open.filter((k) => k !== key) };
  if (key !== activeKey) return { state: next, goTo: undefined };
  const neighbor = order[at + 1] ?? order[at - 1];
  return { state: next, goTo: neighbor === undefined ? null : neighbor };
}

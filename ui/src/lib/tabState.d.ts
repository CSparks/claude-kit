// Types for the plain-JS project-tab state (tabState.mjs).

export interface TabState {
  open: string[];
  pinned: string[];
}
export declare function initialTabs(pinned: string[]): TabState;
export declare function withActive(state: TabState, activeKey: string | null): TabState;
export declare function openTab(state: TabState, key: string): TabState;
export declare function togglePin(state: TabState, key: string): TabState;
export declare function closeTab(
  state: TabState,
  key: string,
  activeKey: string | null,
): { state: TabState; goTo: string | null | undefined };
export declare function orderedTabs(state: TabState): Array<{ key: string; pinned: boolean }>;

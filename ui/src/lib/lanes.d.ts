// Types for the board lanes and card sort (lanes.mjs).

export type LaneStatus = 'todo' | 'doing' | 'review' | 'done';
export declare const LANES: ReadonlyArray<{ status: LaneStatus; label: string }>;
export declare const STATUS_LABELS: Record<string, string>;
export declare function sortCards<T extends { id: string; priority: string }>(tickets: T[], priorities: string[]): T[];
export declare function leadMarker(priority: string): 'critical' | 'high' | null;

export type Lane = { status: LaneStatus; label: string };
export type MoveOutcome = 'none' | 'refused-done' | 'needs-reason' | 'direct';
export declare const TYPE_FILTERS: readonly ['all', 'bug', 'feature', 'tech-debt'];
export declare const DONE_WINDOW_HOURS: 24;
export declare const MOVE_TOAST_MS: 4000;
export declare const DONE_EMPTY: 'Nothing closed in the last day';
export declare const DONE_STATUS: 'done';
export declare function planMove(from: string, to: string): MoveOutcome;
export declare function moveTargets(from: string): Lane[];
export declare function sortDone<T extends { id: string; closedAt?: string }>(tickets: T[]): T[];
export declare function matchesFind(ticket: { id: string; title: string }, needle: string): boolean;

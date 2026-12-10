// Types for the board lanes and card sort (lanes.mjs).

export type LaneStatus = 'todo' | 'doing' | 'review' | 'done';
export declare const LANES: ReadonlyArray<{ status: LaneStatus; label: string }>;
export declare const STATUS_LABELS: Record<string, string>;
export declare function sortCards<T extends { id: string; priority: string }>(tickets: T[], priorities: string[]): T[];
export declare function leadMarker(priority: string): 'critical' | 'high' | null;

// Types for the Overview panel logic (overview.mjs).

export declare const NARROW_ROWS: { lead: number; other: number };
export declare function summarize(tickets: Array<{ status: string }>): { open: number; review: number; doing: number; todo: number };
export declare function overviewPanels<
  T extends { id: string; priority: string; status: string },
  Q extends { status: string; unseen?: boolean },
  M extends { unread?: boolean },
>(input: { tickets?: T[]; priorities?: string[]; questions?: Q[]; mentions?: M[] }): {
  waiting: T[];
  questions: Q[];
  mentions: M[];
  doing: T[];
  next: T[];
};

// The API DTOs, written BY HAND from the real KIT-T131 server services (never generated, never
// lifted from the workflow client's types — that file had a snake_case/camelCase mismatch bug).
// Every field here mirrors a `server/services/*.mjs` shape verbatim: camelCase end to end.

// GET /api/me — the resolved viewer identity (routes/me.mjs). `alias` is the human's configurable
// handle (KIT_USER / registry `user` / 'user'); the UI derives every author/agent/viewer from it.
export interface Me {
  alias: string;
}

// GET /api/projects — one row per adopted project (services/projects.mjs projectSummaries).
export interface ProjectSummary {
  key: string;
  name: string;
  displayName: string; // human tab title (KIT-T137); server defaults it to the key
  openCount: number;
  reviewCount: number;
  lastActivity: string | null; // newest history stamp (YYYY-MM-DDTHH:MM) of any item in the project
  types: string[];    // this project's configured classifications (config.yml) — create-form options
  priorities: string[]; // config.priorities, highest first
}

// PATCH /api/projects/:key response (services/writes.mjs setProjectDisplayName).
export interface ProjectPatchResult {
  key: string;
  displayName: string;
}

// GET /api/projects/:key/tickets — board rows (services/projects.mjs ticketListItem).
export interface TicketListItem {
  id: string;
  type: string;
  status: string;
  priority: string;
  title: string;
  milestone: string | null;
  closedAt?: string; // UTC ISO minute; present only on tickets returned by the closed-in-the-last-N-hours window
}

// GET /api/projects/:key/{questions,decisions,inbox,notes} (services/projects.mjs storeItem).
export interface StoreItem {
  id: string;
  type: string;
  status: string;
  title: string;
}

// One acceptance-criterion checkbox (ticket-parse.mjs parseAcceptance). `index` is the addressing
// key the tick/untick endpoints take — never the array position the client happens to render at.
export interface AcceptanceCriterion {
  index: number;
  text: string;
  checked: boolean;
}

// A frontmatter link edge (ticket-detail.mjs mapLinks: { rel, to }).
export interface TicketLink {
  rel: string;
  to: string;
}

// A structured History event line (ticket-detail.mjs: { ts, event, detail }).
export interface HistoryEvent {
  ts: string;
  event: string;
  detail: string;
}

// A durable comment with @mention + per-agent unread state (ticket-detail.mjs mapComments).
export interface TicketComment {
  ref: string;
  ordinal: number;
  ts: string;
  author: string;
  text: string;
  mentions: string[];
  mentionsAgent: boolean;
  unread: boolean;
}

// GET /api/projects/:key/tickets/:id — the full detail DTO (ticket-detail.mjs buildTicketDetail).
export interface TicketDetail {
  id: string;
  scope: string;
  type: string;
  status: string;
  priority: string;
  title: string;
  milestone: string | null;
  parent: string | null;
  archived: boolean;
  remoteUrl: string | null; // origin web base for commit-sha chip permalinks (KIT-T148)
  links: TicketLink[];
  description: string;
  acceptanceCriteria: AcceptanceCriterion[];
  notes: string;
  history: HistoryEvent[];
  comments: TicketComment[];
}

// A single WAITING-ON-YOU item (services/waiting.mjs). `id`/`title` present on review items.
export type WaitingKind = 'review' | 'question' | 'needs';
export interface WaitingItem {
  kind: WaitingKind;
  id?: string;
  title?: string;
  updated?: string;
  text: string;
}

// GET /api/waiting — one group per project with waiting items (services/waiting.mjs waitingBoard); review tickets come newest first.
export interface WaitingGroup {
  project: string;
  label: string; // the project's proper name
  active: boolean;
  items: WaitingItem[];
}

// POST /api/projects/:key/tickets/:id/comments response (services/writes.mjs postComment).
export interface CommentResult {
  id: string;
  ref: string;
  ordinal: number;
  mentions: string[];
  spilled: boolean;
}

// POST /api/projects/:key/tickets/:id/criteria/:index/{tick,untick} (writes.mjs setTicketCriterion).
export interface CriterionResult {
  id: string;
  index: number;
  checked: boolean;
  criterion: string;
}

// POST /api/projects/:key/tickets/:id/criteria (writes.mjs addTicketCriterion).
export interface CriterionAddResult {
  id: string;
  criterion: string;
}

// POST /api/projects/:key/tickets (writes.mjs createTicket) — the id is MINTED server-side.
export interface TicketCreateResult {
  id: string;
  file: string;
}

// POST /api/projects/:key/tickets/:id/status response (services/writes.mjs setTicketStatus).
export interface StatusResult {
  id: string;
  from: string;
  to: string;
  archived: boolean;
  warnings: string[];
}

// One cross-project @mention of the resolved user (services/mentions.mjs collectMentions).
export interface Mention {
  projectKey: string;
  projectName: string;
  writable: boolean;
  id: string;        // the ticket id the comment lives on
  ref: string;       // store-wide comment ref, <id>#<ordinal>
  ordinal: number;   // comment ordinal within the ticket (the #comment-<n> anchor)
  author: string;
  ts: string;
  excerpt: string;
  unread: boolean;
}

// One project's mention totals in the inbox payload; every project is listed (services/mentions.mjs collectMentions).
export interface MentionProject {
  key: string;
  name: string;
  total: number;
  unread: number;
}

// GET /api/mentions — the inbox payload (services/mentions.mjs collectMentions).
export interface MentionsResponse {
  agent: string;
  unreadCount: number;
  mentions: Mention[];
  projects: MentionProject[];
}

// POST /api/mentions/ack response (services/mentions.mjs ackMention).
export interface AckResult {
  projectKey: string;
  ref: string;
  agent: string;
  already: boolean;
}

// POST /api/mentions/ack-all response (services/mentions.mjs ackAllMentions).
export interface AckAllResult {
  agent: string;
  acked: number;
  skipped: number;
}

// GET /api/questions — the questions Chris asks and their answers (services/questions.mjs).
export type QuestionStatus = 'open' | 'answered' | 'dismissed';

export interface QuestionAnswer {
  at: string;
  by: string;
  text: string;
}

export interface Question {
  id: string;
  asked: string;
  project: string;
  projectName: string;
  words: string;
  message: string;
  status: QuestionStatus;
  answers: QuestionAnswer[];
  dismissed: { at: string; reason: string } | null;
  unseen: boolean;
}

export interface QuestionCounts {
  open: number;
  answered: number;
  dismissed: number;
  total: number;
  unseen: number;
  seenUpTo: string;
}

export interface QuestionProject {
  name: string;
  label: string;
  total: number;
  open: number;
}

export interface QuestionsView {
  records: Question[];
  total: number; // matches over all pages
  page: number;
  pageSize: number;
  pages: number;
  counts: QuestionCounts;
  projects: QuestionProject[];
}

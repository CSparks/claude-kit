// The API client. Convention lifted from the workflow client (services/api.ts:29-56): a generic
// fetch wrapper that unwraps the server's `{ data, meta }` envelope. Extended for KIT-T131's
// typed guards — a 4xx carries `{ error: { code, message } }`, so a rejection (403 human_only,
// 422 evidence_floor, 409 not_writable) becomes an ApiError the UI surfaces inline rather than
// swallowing. All requests are same-origin (/api) — the Vite dev proxy forwards to the API.

import type {
  Me, ProjectSummary, ProjectPatchResult, TicketListItem, StoreItem, TicketDetail,
  WaitingGroup, CommentResult, StatusResult, MentionsResponse, AckResult, AckAllResult,
  CriterionResult, CriterionAddResult, TicketCreateResult, QuestionCounts, QuestionsView,
} from '../types';

const API_BASE = '/api';

// A typed server error. `code` is the guard discriminator (human_only | evidence_floor |
// not_writable | not_found | …); `message` is the human-readable guard text to show inline.
export class ApiError extends Error {
  status: number;
  code: string;
  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
  }
}

interface Envelope<T> {
  data: T;
  meta?: Record<string, unknown>;
}

// Core request: parse the envelope on success, throw a typed ApiError on any non-2xx. A body that
// fails to parse still yields a meaningful ApiError (never a bare "unexpected token").
async function request<T>(endpoint: string, options?: RequestInit): Promise<T> {
  const response = await fetch(`${API_BASE}${endpoint}`, {
    ...options,
    headers: { 'Content-Type': 'application/json', ...options?.headers },
  });

  let body: unknown = null;
  try {
    body = await response.json();
  } catch {
    body = null;
  }

  if (!response.ok) {
    const err = (body as { error?: { code?: string; message?: string } })?.error;
    throw new ApiError(response.status, err?.code ?? 'error', err?.message ?? `request failed (${response.status})`);
  }
  return (body as Envelope<T>).data;
}

// ---- reads ----
export const getMe = () => request<Me>('/me');
// Every part of the page asks for the project list; they share one request for a few seconds.
const PROJECTS_SHARE_MS = 4000;
let sharedProjects: { at: number; promise: Promise<ProjectSummary[]> } | null = null;

export function getProjects(): Promise<ProjectSummary[]> {
  if (sharedProjects && Date.now() - sharedProjects.at < PROJECTS_SHARE_MS) return sharedProjects.promise;
  const promise = request<ProjectSummary[]>('/projects');
  const entry = { at: Date.now(), promise };
  sharedProjects = entry;
  promise.catch(() => { if (sharedProjects === entry) sharedProjects = null; });
  return promise;
}
export const getWaiting = () => request<WaitingGroup[]>('/waiting');

// `closedWithinHours` adds the tickets closed in that window (each with `closedAt`) to the open ones.
export function getTickets(key: string, opts: { status?: string; closedWithinHours?: number } = {}) {
  const params = new URLSearchParams();
  if (opts.status) params.set('status', opts.status);
  if (opts.closedWithinHours) params.set('closedWithinHours', String(opts.closedWithinHours));
  const query = params.toString();
  return request<TicketListItem[]>(`/projects/${key}/tickets${query ? `?${query}` : ''}`);
}

export function getTicket(key: string, id: string, agent?: string) {
  const query = agent ? `?agent=${encodeURIComponent(agent)}` : '';
  return request<TicketDetail>(`/projects/${key}/tickets/${id}${query}`);
}

export const getStore = (key: string, store: string) =>
  request<StoreItem[]>(`/projects/${key}/${store}`);

export function getMentions(opts: { agent?: string; project?: string } = {}) {
  const params = new URLSearchParams();
  if (opts.agent) params.set('agent', opts.agent);
  if (opts.project) params.set('project', opts.project);
  const query = params.toString();
  return request<MentionsResponse>(`/mentions${query ? `?${query}` : ''}`);
}

// ---- writes (markdown truth via the t.mjs code paths; a guard rejection is a typed ApiError) ----
export function postComment(key: string, id: string, payload: { text: string; author: string }) {
  return request<CommentResult>(`/projects/${key}/tickets/${id}/comments`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function postStatus(
  key: string,
  id: string,
  payload: { status: string; agent: string; comment?: { text: string } },
) {
  return request<StatusResult>(`/projects/${key}/tickets/${id}/status`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

// Ticking a criterion is its own verb in the URL, so the tick and the untick are separate audited
// writes (KIT-T153). A 409 stale_criterion means the view is behind — refetch, don't retry.
export function postCriterionState(key: string, id: string, index: number, checked: boolean) {
  return request<CriterionResult>(
    `/projects/${key}/tickets/${id}/criteria/${index}/${checked ? 'tick' : 'untick'}`,
    { method: 'POST', body: JSON.stringify({}) },
  );
}

export function postCriterion(key: string, id: string, payload: { text: string }) {
  return request<CriterionAddResult>(`/projects/${key}/tickets/${id}/criteria`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function createTicket(
  key: string,
  payload: { type: string; title: string; priority?: string; description?: string },
) {
  return request<TicketCreateResult>(`/projects/${key}/tickets`, {
    method: 'POST',
    body: JSON.stringify(payload),
  });
}

export function patchProject(key: string, payload: { displayName: string }) {
  return request<ProjectPatchResult>(`/projects/${key}`, {
    method: 'PATCH',
    body: JSON.stringify(payload),
  });
}

export function ackMention(payload: { projectKey: string; ref: string; agent?: string }) {
  return request<AckResult>('/mentions/ack', { method: 'POST', body: JSON.stringify(payload) });
}

// Acks every unread mention, or only those of `project` (a project key) when given.
export function ackAllMentions(opts: { agent?: string; project?: string } = {}) {
  const { agent, project } = opts;
  return request<AckAllResult>('/mentions/ack-all', {
    method: 'POST',
    body: JSON.stringify({ ...(agent ? { agent } : {}), ...(project ? { project } : {}) }),
  });
}

export function getQuestions(filter: { project?: string; status?: string; q?: string; page?: number; pageSize?: number }) {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(filter)) if (value) params.set(key, String(value));
  const query = params.toString();
  return request<QuestionsView>(`/questions${query ? `?${query}` : ''}`);
}

// Marks every answer up to `upTo` seen, on disk, so the count is the same everywhere.
export const markQuestionsSeen = (upTo: string) =>
  request<QuestionCounts>('/questions/seen', { method: 'POST', body: JSON.stringify({ upTo }) });

// Server-sent counts: the callback runs once on connect and again whenever any session records a question or an answer.
export function watchQuestionCounts(onCounts: (counts: QuestionCounts) => void): () => void {
  const source = new EventSource(`${API_BASE}/questions/stream`);
  source.addEventListener('counts', (event) => onCounts(JSON.parse((event as MessageEvent<string>).data) as QuestionCounts));
  return () => source.close();
}

// Fired after a project-meta write so live views (the Nav tabs) refetch without a reload.
export const PROJECTS_CHANGED_EVENT = 'kit:projects-changed';
export const announceProjectsChanged = () => {
  sharedProjects = null;
  window.dispatchEvent(new Event(PROJECTS_CHANGED_EVENT));
};

// Fired after a mention ack so the nav's unread badge refetches without a reload.
export const MENTIONS_CHANGED_EVENT = 'kit:mentions-changed';
export const announceMentionsChanged = () => window.dispatchEvent(new Event(MENTIONS_CHANGED_EVENT));

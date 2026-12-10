// The closed-tickets window: how far back "recently closed" reaches, and the stamp shapes it compares.
// History stamps are UTC minutes (`YYYY-MM-DDTHH:MM`, scripts/md-body.mjs stamp()); the window start
// has the same shape so the cache compares them as plain text.

import { ApiError } from '../lib/errors.mjs';
import { STATUS } from '../lib/status.mjs';

const MAX_HOURS = 168;
const MS_PER_HOUR = 3600000;
const STAMP_LENGTH = 16;
const WHOLE_NUMBER = /^\d+$/;

/** Hours from the `closedWithinHours` query value: null when absent or empty, else a whole number 1..168. */
export function parseWindowHours(raw) {
  if (raw === undefined || raw === null || raw === '') return null;
  const text = String(raw);
  const hours = WHOLE_NUMBER.test(text) ? Number(text) : NaN;
  if (!(hours >= 1 && hours <= MAX_HOURS)) {
    throw new ApiError(STATUS.BAD_REQUEST, `closedWithinHours must be a whole number of hours from 1 to ${MAX_HOURS}`, 'bad_request');
  }
  return hours;
}

/** The stamp `hours` before `now`, as UTC `YYYY-MM-DDTHH:MM`. */
export function windowStart(now, hours) {
  return new Date(now.getTime() - hours * MS_PER_HOUR).toISOString().slice(0, STAMP_LENGTH);
}

/** A History stamp (`YYYY-MM-DDTHH:MM` or a bare date) as an ISO UTC instant. */
export function closedAtIso(ts) {
  return ts.includes('T') ? `${ts}:00Z` : `${ts}T00:00:00Z`;
}

// local-date — the local calendar date as YYYY-MM-DD, the date a dated research note is named by (KIT-T641).
//   localDate(date) -> 'YYYY-MM-DD' of that date on the local calendar

export const localDate = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

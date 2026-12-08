// Page controls for a long list: "21 to 40 of 137", first / previous / next / last, and the number of rows per page.
// The caller owns the page and the size; this part only draws them and reports a change.

import './Pager.css';

interface PagerProps {
  page: number;
  pages: number;
  total: number;
  pageSize: number;
  sizes: number[];
  onPage: (page: number) => void;
  onSize: (size: number) => void;
}

export function Pager({ page, pages, total, pageSize, sizes, onPage, onSize }: PagerProps) {
  const from = total === 0 ? 0 : (page - 1) * pageSize + 1;
  const to = Math.min(total, page * pageSize);
  return (
    <nav className="pager" aria-label="Pages">
      <span className="pager-range">{from} to {to} of {total}</span>
      <span className="pager-buttons">
        <button className="btn" disabled={page <= 1} onClick={() => onPage(1)}>First</button>
        <button className="btn" disabled={page <= 1} onClick={() => onPage(page - 1)}>Previous</button>
        <span className="pager-page">Page {page} of {pages}</span>
        <button className="btn" disabled={page >= pages} onClick={() => onPage(page + 1)}>Next</button>
        <button className="btn" disabled={page >= pages} onClick={() => onPage(pages)}>Last</button>
      </span>
      <label className="pager-size">Per page
        <select className="input" value={pageSize} onChange={(e) => onSize(Number(e.target.value))}>
          {sizes.map((n) => <option key={n} value={n}>{n}</option>)}
        </select>
      </label>
    </nav>
  );
}

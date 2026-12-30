//! The tables of the work-item database (scripts/hydrate-db.mjs, scripts/item-front.mjs).

/// A database stamped with another version is deleted and built again from the store files.
pub const SCHEMA_VERSION: &str = "6";

pub const SCHEMA: &str = "
CREATE TABLE items (
  id        TEXT PRIMARY KEY,
  scope     TEXT NOT NULL,
  store     TEXT NOT NULL,
  type      TEXT,
  status    TEXT,
  priority  TEXT,
  title     TEXT,
  summary   TEXT,
  body_len  INTEGER,
  parent    TEXT,
  milestone TEXT,
  num       INTEGER,
  archived  INTEGER NOT NULL DEFAULT 0,
  file      TEXT NOT NULL,
  fts_rowid INTEGER
);
CREATE INDEX idx_items_scope    ON items(scope);
CREATE INDEX idx_items_store    ON items(store);
CREATE INDEX idx_items_status   ON items(status);
CREATE INDEX idx_items_priority ON items(priority);
CREATE INDEX idx_items_parent   ON items(parent);
CREATE INDEX idx_items_type     ON items(type);
CREATE INDEX idx_items_scope_store ON items(scope, store);
CREATE INDEX idx_items_file        ON items(file, scope);
CREATE INDEX idx_items_scope_store_num ON items(scope, store, num);

CREATE TABLE links (
  from_id TEXT NOT NULL,
  rel     TEXT NOT NULL,
  to_id   TEXT NOT NULL
);
CREATE INDEX idx_links_from ON links(from_id);
CREATE INDEX idx_links_to   ON links(to_id);
CREATE INDEX idx_links_rel  ON links(rel);

CREATE TABLE aka (
  item_id TEXT NOT NULL,
  alias   TEXT NOT NULL
);
CREATE INDEX idx_aka_item  ON aka(item_id);
CREATE INDEX idx_aka_alias ON aka(alias);

CREATE TABLE artifacts (
  path        TEXT NOT NULL,
  produced_by TEXT,
  informs     TEXT
);
CREATE INDEX idx_artifacts_produced ON artifacts(produced_by);

CREATE TABLE history (
  item_id TEXT NOT NULL,
  ts      TEXT,
  event   TEXT,
  detail  TEXT
);
CREATE INDEX idx_history_item  ON history(item_id, ts);
CREATE INDEX idx_history_ts    ON history(ts);
CREATE INDEX idx_history_event ON history(event);

CREATE VIRTUAL TABLE items_fts USING fts5(id UNINDEXED, title, body);

CREATE TABLE source_files (
  relpath TEXT NOT NULL,
  scope   TEXT NOT NULL,
  mtime   REAL,
  size    INTEGER,
  PRIMARY KEY (relpath, scope)
);

CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
";

/// Beside the versioned schema: a kit version that does not know it shares the database. Each row carries the file's
/// time and size as read, and holds only while they equal the file's row in `source_files`.
pub const FRONTS: &str = "CREATE TABLE IF NOT EXISTS item_front (
  relpath TEXT NOT NULL,
  scope   TEXT NOT NULL,
  mtime   REAL,
  size    INTEGER,
  fields  TEXT NOT NULL,
  PRIMARY KEY (scope, relpath)
) WITHOUT ROWID";

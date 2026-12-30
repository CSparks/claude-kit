//! A search of files outside the index, read off the disk: logs, build output, a plain folder (scripts/q-scan-dir.mjs,
//! scripts/q-scan-path.mjs). It stops at a time or a number of files, and says so.

use std::rc::Rc;
use std::time::{Duration, Instant};

use kit_base::jspath;
use kit_base::local_path::LocalPath;
use kit_store::dispatch::code_index_extract::classify;

use crate::ctx::Ctx;
use crate::index::source::{is_text_file, File};
use crate::index::Index;
use crate::row::Row;
use crate::text::seconds;
use crate::{Rows, Stop};

const MAX_FILE_BYTES: u64 = 40 * 1024 * 1024;
const MAX_FILES: usize = 50_000;
const BUDGET: Duration = Duration::from_secs(20);
const SKIPPED_SHOWN: usize = 3;
const NEVER_ENTERED: [&str; 3] = [".git", "node_modules", ".cache"];
/// Entered only when one is the target itself.
const BUILD_DIRS: [&str; 3] = ["target", ".venv", "__pycache__"];

pub struct Scan {
    pub index: Rc<Index>,
    skipped: Vec<(String, &'static str)>,
    pub is_cut: bool,
    build_dirs: Vec<String>,
}

struct Walk {
    index: Index,
    skipped: Vec<(String, &'static str)>,
    build_dirs: Vec<String>,
    deadline: Instant,
}

impl Walk {
    /// Lists one file; false when the scan has reached its end.
    fn add(&mut self, path: &LocalPath) -> bool {
        if Instant::now() > self.deadline || self.index.files.len() >= MAX_FILES {
            return false;
        }
        let rel = jspath::slashed(path.as_str());
        let refused = match path.metadata() {
            Err(_) => Some("unreadable"),
            Ok(meta) if meta.len() > MAX_FILE_BYTES => Some("too large"),
            Ok(_) if is_text_file(path.as_str()) != Some(true) => Some("binary"),
            Ok(_) => None,
        };
        if let Some(reason) = refused {
            self.skipped.push((rel, reason));
            return true;
        }
        let (kind, lang) = classify(&rel).map_or(("code", "text"), |class| (class.kind, class.lang));
        let kind = if kind == "config" { "code" } else { kind };
        self.index.files.push(File { rel, abs: path.to_string(), kind: kind.to_string(), lang: lang.to_string(), ..File::default() });
        true
    }

    fn folder(&mut self, dir: &LocalPath) -> bool {
        let Ok(entries) = dir.entries() else { return true };
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else { continue };
            if NEVER_ENTERED.contains(&name.as_str()) {
                continue;
            }
            let Some(child) = dir.join(&name) else { continue };
            let goes_on = if kind.is_dir() && BUILD_DIRS.contains(&name.as_str()) {
                if !self.build_dirs.contains(&name) {
                    self.build_dirs.push(name);
                }
                true
            } else if kind.is_dir() {
                self.folder(&child)
            } else {
                !kind.is_file() || self.add(&child)
            };
            if !goes_on {
                return false;
            }
        }
        true
    }
}

pub fn scan(ctx: &Ctx, target: &str) -> Result<Scan, Stop> {
    let base = ctx.local(".", target).map_err(Stop::Message)?;
    let meta = base.metadata().map_err(|_| Stop::message(format!("q --dir: {base} does not exist")))?;
    let mut walk = Walk { index: Index::default(), skipped: Vec::new(), build_dirs: Vec::new(), deadline: Instant::now() + BUDGET };
    let is_whole = if meta.is_file() { walk.add(&base) } else { walk.folder(&base) };
    Ok(Scan { index: Rc::new(walk.index), skipped: walk.skipped, is_cut: !is_whole, build_dirs: walk.build_dirs })
}

/// What an empty or cut-short answer says of the scan.
pub fn summary(ctx: &Ctx, target: &str, scan: &Scan) -> String {
    let read = scan.index.files.len();
    let mut parts = vec![format!("searched {read} file{} under {}", if read == 1 { "" } else { "s" }, jspath::slashed(&ctx.resolve(target)))];
    if read == 0 && !scan.is_cut {
        parts.push("no readable files there (a relative --dir resolves against the current directory)".to_string());
    }
    if scan.is_cut {
        let budget = seconds(BUDGET.as_millis() as f64);
        parts.push(format!("STOPPED at {budget} or {MAX_FILES} files: too big to read whole, so \"no results\" proves nothing; name a subdirectory or file"));
    }
    if !scan.build_dirs.is_empty() {
        parts.push(format!("not entered: {} (name one as the target to scan it)", scan.build_dirs.join(", ")));
    }
    if !scan.skipped.is_empty() {
        let name = |(rel, reason): &(String, &str)| format!("{} ({reason})", rel.rsplit('/').next().unwrap_or(rel));
        let names: Vec<String> = scan.skipped.iter().take(SKIPPED_SHOWN).map(name).collect();
        let more = if scan.skipped.len() > SKIPPED_SHOWN { ", …" } else { "" };
        parts.push(format!("NOT read: {} ({}{more})", scan.skipped.len(), names.join(", ")));
    }
    parts.join("; ")
}

/// The hits of `search` over a scan of `path`, their places relative to `root` when it is given. An empty or cut-short scan
/// adds its summary.
pub fn scan_rows(ctx: &Ctx, path: &str, root: Option<&str>, search: impl FnOnce(Rc<Index>) -> Rows) -> Rows {
    let scan = scan(ctx, path)?;
    let base = root.map(|root| format!("{}/", jspath::slashed(&ctx.resolve(root))));
    let shorten = |loc: &str| base.as_ref().and_then(|base| loc.strip_prefix(base.as_str())).unwrap_or(loc).to_string();
    let mut hits: Vec<Row> = search(Rc::clone(&scan.index))?.into_iter().filter(|row| !row.is_note()).map(|row| row.moved(shorten)).collect();
    if hits.is_empty() || scan.is_cut {
        hits.push(Row::scanned(summary(ctx, path, &scan)));
    }
    Ok(hits)
}

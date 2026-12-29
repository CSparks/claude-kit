//! The answer to one `code`, `sym` or `file` call (`codeVerbRows`, scripts/code-index-query.mjs): the options are read, the
//! tree is picked, the search runs, and an answer without hits says what was not searched.

use std::rc::Rc;

use kit_base::jspath;

use crate::closed::Room;
use crate::ctx::{exists, join, relative, Ctx};
use crate::filter::drop_legacy;
use crate::flags::{parse, Flags, PathTest};
use crate::index::{Index, Indexes, Source};
use crate::row::Row;
use crate::scan_dir::{scan_rows, summary};
use crate::target::{self, Lost, Target};
use crate::verbs::{self, Search};
use crate::{gap_hints, hints, registry, rev, Rows, Stop};

pub struct Call<'a> {
    pub ctx: &'a Rc<Ctx>,
    pub indexes: Indexes,
    pub verb: &'a str,
    pub args: &'a [String],
    pub root: &'a str,
    /// Where the files of `root` come from.
    pub source: Source,
    /// The caller's repo when `root` is another tree.
    pub caller_root: Option<&'a str>,
}

fn has_hit(rows: &[Row]) -> bool {
    rows.iter().any(|row| !row.is_note())
}

/// `q code|sym|file … --registry <crate>`: the search over the crate's files, places absolute.
pub fn registry_rows(ctx: &Rc<Ctx>, verb: &str, spec: &str, args: &[String], root: &str) -> Rows {
    if spec.is_empty() {
        return Ok(vec![Row::note("usage: q code|sym|file … --registry <crate-version | crate>")]);
    }
    let dir = registry::crate_dir(ctx, spec, root)?;
    let source = Source::Listed(Rc::new(Index { files: registry::crate_files(&dir), ..Index::default() }));
    let call = Call { ctx, indexes: Indexes::default(), verb, args, root: &dir, source, caller_root: Some(root) };
    let prefix = jspath::slashed(&dir);
    Ok(call.rows()?.into_iter().map(|row| row.moved(|loc| format!("{prefix}/{loc}"))).collect())
}

impl Call<'_> {
    pub fn rows(&self) -> Rows {
        let mut rows = self.answer()?;
        if has_hit(&rows) || rows.iter().any(|row| row.stopped) {
            return Ok(rows);
        }
        if rows.iter().any(|row| row.scanned) {
            rows.push(hints::no_hits());
            return Ok(rows);
        }
        let is_code = self.verb == "code";
        rows.extend(hints::unchecked_frameworks(self.ctx, self.root));
        rows.extend(is_code.then(|| hints::outside_index(self.args)).flatten());
        rows.extend((is_code || self.verb == "file").then(|| hints::not_indexed(self.ctx, self.args, self.root)).flatten());
        rows.extend(is_code.then(hints::no_hits));
        Ok(rows)
    }

    fn answer(&self) -> Rows {
        let (text, mut flags) = parse(self.args);
        if let Some(unknown) = flags.unknown.first() {
            // An option this search lacks is filed as a gap, which the JavaScript does.
            let hint = gap_hints::hint(self.verb, unknown).ok_or(Stop::HandOver)?;
            return Ok(vec![Row::note(format!("q {} does not take {unknown}. {hint}", self.verb))]);
        }
        if let Some(rev) = flags.rev.clone() {
            return self.at_revision(&text, &flags, &rev);
        }
        let target = match target::resolve(self.ctx, &flags, self.root, &self.source) {
            Ok(target) => target,
            Err(Lost::Note(row)) => return Ok(vec![row]),
            Err(Lost::Stop(stop)) => return Err(stop),
        };
        flags.path = target.path.clone();
        if !flags.clean_room {
            return self.in_target(&text, flags, &target);
        }
        let room = match Room::open(self.ctx, &[self.root, &target.root, self.caller_root.unwrap_or_default()]) {
            Ok(room) => Rc::new(room),
            Err(refusal) => return Ok(vec![refusal]),
        };
        let within = |path: &str| self.ctx.resolve_in(&target.root, path);
        let named: Vec<String> = std::iter::once(target.path.as_deref().unwrap_or(".")).chain(flags.any_paths.iter().flatten().map(String::as_str)).map(within).collect();
        if let Some(refusal) = room.refuse(&named) {
            return Ok(vec![refusal]);
        }
        flags.closed = Some(self.closed_under(&room, &target.root));
        let mut rows = self.in_target(&text, flags, &target)?;
        rows.push(room.note());
        Ok(rows)
    }

    /// Is a path of `root` one the room closes.
    fn closed_under(&self, room: &Rc<Room>, root: &str) -> PathTest {
        let (room, ctx, root) = (Rc::clone(room), Rc::clone(self.ctx), root.to_string());
        Rc::new(move |rel| room.closes(&ctx.resolve_in(&root, rel)))
    }

    fn at_revision(&self, text: &str, flags: &Flags, revision: &str) -> Rows {
        let room = match flags.clean_room.then(|| Room::open(self.ctx, &[self.root, self.caller_root.unwrap_or_default()])).transpose() {
            Ok(room) => room.map(Rc::new),
            Err(refusal) => return Ok(vec![refusal]),
        };
        let named: Vec<String> = flags.paths.iter().map(|path| self.ctx.resolve_in(self.root, path)).collect();
        if let Some(refusal) = room.as_ref().and_then(|room| room.refuse(&named)) {
            return Ok(vec![refusal]);
        }
        let search = |dir: &str, index: Rc<Index>| {
            // The scratch folder mirrors the checkout, so a path in it is judged at the same place in the checkout.
            let closed = room.as_ref().map(|room| {
                let (inner, dir, ctx) = (self.closed_under(room, self.root), dir.to_string(), Rc::clone(self.ctx));
                Rc::new(move |rel: &str| inner(&relative(&dir, &ctx.resolve_in(&dir, rel)))) as PathTest
            });
            let flags = Flags { path: None, paths: Vec::new(), any_paths: None, rev: None, closed, ..flags.clone() };
            self.search(text, &flags, dir, &Source::Listed(index))
        };
        let mut rows = rev::rows(self.ctx, self.verb, flags, self.root, revision, search)?;
        rows.extend(room.map(|room| room.note()));
        Ok(rows)
    }

    fn search(&self, text: &str, flags: &Flags, root: &str, source: &Source) -> Rows {
        verbs::rows(self.verb, &Search { ctx: self.ctx, indexes: &self.indexes, root, source, text, flags })
    }

    /// The place on disk of a lone `--path` no indexed file is at or under: an ignored log, build output.
    fn unindexed_path(&self, flags: &Flags, target: &Target) -> Result<Option<String>, Stop> {
        let Some(path) = flags.one_path().and_then(|_| hints::literal_paths(flags).first().copied()) else { return Ok(None) };
        let place = self.ctx.resolve_in(&target.root, path);
        if place == self.ctx.resolve(&target.root) || !exists(&place) {
            return Ok(None);
        }
        let index = self.indexes.of(self.ctx, &target.source, &target.root, true)?;
        Ok((!hints::holds(&index.files, path)).then_some(place))
    }

    fn in_target(&self, text: &str, mut flags: Flags, target: &Target) -> Rows {
        drop_legacy(&mut flags, &target.root);
        let found = self.search(text, &flags, &target.root, &target.source)?;
        let is_empty = !has_hit(&found);
        if is_empty && self.verb == "code" && target.scanned.is_none() {
            if let Some(place) = self.unindexed_path(&flags, target)? {
                let flags = Flags { path: None, ..flags };
                let root = target.prefix.is_none().then_some(target.root.as_str());
                return scan_rows(self.ctx, &place, root, |index| self.search(text, &flags, &place, &Source::Listed(index)));
            }
        }
        let mut rows: Vec<Row> = match &target.prefix {
            Some(prefix) => found.into_iter().map(|row| row.moved(|loc| format!("{prefix}/{loc}"))).collect(),
            None => found,
        };
        if is_empty {
            rows.extend(hints::stray_path(self.ctx, &flags, &target.root));
        }
        if is_empty && target.scanned.is_none() && !hints::literal_paths(&flags).is_empty() {
            let index = self.indexes.of(self.ctx, &target.source, &target.root, true)?;
            rows.extend(hints::unmatched_paths(&index.files, &flags, &target.root));
        }
        let summed = target.scanned.as_ref().filter(|(scan, _)| is_empty || scan.is_cut);
        rows.extend(summed.map(|(scan, dir)| Row::note(summary(self.ctx, dir, scan))));
        Ok(rows)
    }
}

/// Where the kit keeps its scripts, from the kit folder.
pub fn script(ctx: &Ctx, name: &str) -> String {
    join(&[&ctx.kit_root, "scripts", name])
}

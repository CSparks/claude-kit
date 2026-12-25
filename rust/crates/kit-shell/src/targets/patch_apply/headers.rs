//! Git's unified diff format, read section by section, and nothing else. A section begins with `diff --git` or a
//! `---`/`+++` pair and names the files it changes; a line the grammar does not hold leaves the whole patch unread.
//! A mail (`git am`) may carry text around its sections.

pub(super) const PATCH_TEXT_LIMIT: usize = 1 << 22;
const DEV_NULL: &str = "/dev/null";
const SECTION_START: &str = "diff --git ";
const OLD_NAME: &str = "--- ";
const NEW_NAME: &str = "+++ ";
const HUNK_START: &str = "@@ -";
const BINARY_PATCH: &str = "GIT binary patch";
const BINARY_NOTE: &str = "Binary files ";
const MODE_LINES: [&str; 7] = [
    "index ", "old mode ", "new mode ", "new file mode ", "deleted file mode ", "similarity index ",
    "dissimilarity index ",
];
const MOVE_LINES: [&str; 4] = ["rename from ", "rename to ", "copy from ", "copy to "];

/// One name a section gives: `prefixed` carries the `a/` or `b/` that rename and copy lines leave out.
pub(super) struct Name {
    path: String,
    prefixed: bool,
}

impl Name {
    /// The path with `strip` leading components removed; empty for `/dev/null`.
    pub(super) fn stripped(&self, strip: f64) -> String {
        if self.path == DEV_NULL {
            return String::new();
        }
        let strip = if self.prefixed { strip } else { strip - 1.0 };
        let parts: Vec<&str> = self.path.split('/').collect();
        let skip = if strip.is_nan() { 0.0 } else { strip.clamp(0.0, (parts.len() - 1) as f64) };
        parts[skip as usize..].join("/")
    }
}

/// The name in the C-style quotes `text` opens with, and the text behind the closing quote.
fn c_quoted(text: &str) -> Option<(String, &str)> {
    let bytes = text.as_bytes();
    let mut name = Vec::new();
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some((String::from_utf8_lossy(&name).into_owned(), &text[i + 1..])),
            b'\\' => {
                i += 1;
                let escaped = *bytes.get(i)?;
                if escaped.is_ascii_digit() {
                    name.push(u8::from_str_radix(text.get(i..i + 3)?, 8).ok()?);
                    i += 2;
                } else {
                    name.push(match escaped {
                        b'\\' | b'"' => escaped,
                        b'a' => 7,
                        b'b' => 8,
                        b't' => b'\t',
                        b'n' => b'\n',
                        b'v' => 11,
                        b'f' => 12,
                        b'r' => b'\r',
                        _ => return None,
                    });
                }
            }
            byte => name.push(byte),
        }
        i += 1;
    }
    None
}

struct Reader<'a> {
    lines: Vec<&'a str>,
    at: usize,
    names: Vec<Name>,
}

/// The line that left the grammar, counted from one.
type Unread = usize;

impl<'a> Reader<'a> {
    fn line(&self) -> Option<&'a str> {
        self.lines.get(self.at).copied()
    }

    fn starts(&self, start: &str) -> bool {
        self.line().is_some_and(|l| l.starts_with(start))
    }

    fn unread<T>(&self) -> Result<T, Unread> {
        Err(self.at + 1)
    }

    fn add(&mut self, path: &str, prefixed: bool) {
        self.names.push(Name { path: path.to_string(), prefixed });
    }

    /// A name up to a tab or the line's end, and its first word too: a date may follow it behind blanks.
    fn add_written(&mut self, written: &str, prefixed: bool) -> Result<(), Unread> {
        if written.starts_with('"') {
            let Some((name, _)) = c_quoted(written) else { return self.unread() };
            self.add(&name, prefixed);
            return Ok(());
        }
        let name = written.split('\t').next().unwrap_or("").trim_end();
        self.add(name, prefixed);
        if let Some((first, _)) = name.split_once(' ') {
            self.add(first, prefixed);
        }
        Ok(())
    }

    // `diff --git a/x b/x`: split at ` b/`, at every blank when there is none.
    fn section_names(&mut self, rest: &str) -> Result<(), Unread> {
        if rest.starts_with('"') {
            let Some((first, behind)) = c_quoted(rest) else { return self.unread() };
            self.add(&first, true);
            return self.add_written(behind.trim_start(), true);
        }
        if let Some(at) = rest.find(" \"") {
            self.add(&rest[..at], true);
            return self.add_written(&rest[at + 1..], true);
        }
        let mark = if rest.contains(" b/") { " b/" } else { " " };
        for (at, _) in rest.match_indices(mark) {
            self.add(&rest[..at], true);
            self.add(&rest[at + 1..], true);
        }
        Ok(())
    }

    // The counts of `@@ -a,b +c,d @@`.
    fn hunk_counts(&self) -> Option<(usize, usize)> {
        let (old, rest) = self.line()?.strip_prefix(HUNK_START)?.split_once(" +")?;
        let (new, _) = rest.split_once(" @@")?;
        let count = |range: &str| {
            let (start, count) = range.split_once(',').unwrap_or((range, "1"));
            start.parse::<usize>().ok()?;
            count.parse::<usize>().ok()
        };
        Some((count(old)?, count(new)?))
    }

    fn hunks(&mut self) -> Result<(), Unread> {
        let mut found = false;
        while self.starts(HUNK_START) {
            let Some((mut old, mut new)) = self.hunk_counts() else { return self.unread() };
            self.at += 1;
            while old > 0 || new > 0 {
                let Some(line) = self.line() else { return self.unread() };
                let (takes_old, takes_new) = match line.bytes().next() {
                    None | Some(b' ') => (1, 1),
                    Some(b'-') => (1, 0),
                    Some(b'+') => (0, 1),
                    Some(b'\\') => (0, 0),
                    Some(_) => return self.unread(),
                };
                let (Some(o), Some(n)) = (old.checked_sub(takes_old), new.checked_sub(takes_new)) else {
                    return self.unread();
                };
                (old, new) = (o, n);
                self.at += 1;
            }
            while self.starts("\\") {
                self.at += 1;
            }
            found = true;
        }
        if found { Ok(()) } else { self.unread() }
    }

    fn pair(&mut self) -> Result<(), Unread> {
        let old = self.line().and_then(|l| l.strip_prefix(OLD_NAME)).unwrap_or("");
        self.add_written(old, true)?;
        self.at += 1;
        let Some(new) = self.line().and_then(|l| l.strip_prefix(NEW_NAME)) else { return self.unread() };
        self.add_written(new, true)?;
        self.at += 1;
        self.hunks()
    }

    fn git_section(&mut self, rest: &str) -> Result<(), Unread> {
        let (start, before) = (self.at, self.names.len());
        self.section_names(rest)?;
        self.at += 1;
        while let Some(line) = self.line() {
            if let Some(moved) = MOVE_LINES.iter().find_map(|m| line.strip_prefix(m)) {
                self.add_written(moved, false)?;
            } else if !MODE_LINES.iter().any(|m| line.starts_with(m)) {
                break;
            }
            self.at += 1;
        }
        if self.starts(OLD_NAME) {
            self.pair()?;
        } else if self.starts(BINARY_PATCH) {
            while self.line().is_some_and(|l| !l.starts_with(SECTION_START) && l != "-- ") {
                self.at += 1;
            }
        } else if self.starts(BINARY_NOTE) {
            self.at += 1;
        }
        if self.names.len() == before { Err(start + 1) } else { Ok(()) }
    }
}

/// The names every section of `text` gives, or the line it could not be read at.
pub(super) fn read_patch(text: &str, mail: bool) -> Result<Vec<Name>, Unread> {
    if text.len() > PATCH_TEXT_LIMIT {
        return Err(1);
    }
    let mut reader = Reader { lines: text.lines().collect(), at: 0, names: Vec::new() };
    while let Some(line) = reader.line() {
        let paired = || reader.lines.get(reader.at + 1).is_some_and(|l| l.starts_with(NEW_NAME));
        if let Some(rest) = line.strip_prefix(SECTION_START) {
            reader.git_section(rest)?;
        } else if line.starts_with(OLD_NAME) && paired() {
            reader.pair()?;
        } else if line.is_empty() || mail {
            reader.at += 1;
        } else {
            return reader.unread();
        }
    }
    Ok(reader.names)
}

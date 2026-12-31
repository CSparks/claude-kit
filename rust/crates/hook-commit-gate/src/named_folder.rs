//! A `git add` or `git commit` names its folder by a literal path or is refused: what the shell would make of anything
//! else is not guessed.

use kit_shell::lead_command_walk::{command_runs, MAX_NESTING};
use kit_shell::shell_segments::{blind_segments, segments};

use crate::parse::GIT_VALUE_OPTIONS;

const FOLDER_FLAGS: [&str; 3] = ["-C", "--git-dir", "--work-tree"];
const ACTS: [&str; 3] = ["add", "stage", "commit"];
/// Characters the shell may read as more than themselves.
const EXPANDS: [char; 8] = ['$', '`', '*', '?', '[', ']', '{', '}'];
/// Brackets inside brackets past this many are read as plain text.
const MOST_BRACKETS: usize = 64;

pub const REFUSAL: &str = "\nBLOCKED: this git add or commit names its folder (-C, --git-dir, --work-tree) by something other than a literal path, so it cannot be told which repository it is for (KIT-T2680). Write the full path out:\n  git -C '<full path>' commit ...\nA folder the same command makes: make it in one call and commit in the next.\n";

/// Splits a command into its words, quotes kept. A quoted text, a substitution and a bracketed group are each one word or
/// part of one.
struct Reader<'a> {
    text: &'a [char],
    escape: char,
    /// The texts inside `(...)` and backticks met on the way.
    inner: Vec<String>,
}

impl Reader<'_> {
    fn at(&self, at: usize) -> Option<char> {
        self.text.get(at).copied()
    }

    /// The end of what opened before `at` and closes with `close`.
    fn closed(&mut self, mut at: usize, close: char, depth: usize) -> usize {
        while let Some(c) = self.at(at) {
            if c == close {
                return at + 1;
            }
            let is_plain = match close {
                '\'' => true,
                '`' => c != self.escape,
                '"' => c != self.escape && c != '`' && !(c == '$' && self.at(at + 1) == Some('(')),
                _ => false,
            };
            at = if is_plain { at + 1 } else { self.end_of(at, depth + 1) };
        }
        self.text.len()
    }

    /// The end of the character at `at`, or of what it opens.
    fn end_of(&mut self, at: usize, depth: usize) -> usize {
        let c = self.text[at];
        if c == self.escape {
            return (at + 2).min(self.text.len());
        }
        if depth > MOST_BRACKETS {
            return at + 1;
        }
        let (from, close) = match (c, self.at(at + 1)) {
            ('$', Some('(')) => (at + 2, ')'),
            ('$', Some('{')) => (at + 2, '}'),
            ('(', _) => (at + 1, ')'),
            ('\'' | '"' | '`', _) => (at + 1, c),
            _ => return at + 1,
        };
        let end = self.closed(from, close, depth);
        if [')', '`'].contains(&close) {
            let text: String = self.text[from..end].iter().collect();
            self.inner.push(text.strip_suffix(close).unwrap_or(&text).to_string());
        }
        end
    }

    /// The words of each command, a comment left out.
    fn commands(&mut self) -> Vec<Vec<String>> {
        let mut commands = Vec::new();
        let mut words = Vec::new();
        let mut word = String::new();
        let mut at = 0;
        while let Some(c) = self.at(at) {
            if c == self.escape && self.at(at + 1) == Some('\n') {
                at += 2;
            } else if c == '#' && word.is_empty() {
                while self.at(at).is_some_and(|c| c != '\n') {
                    at += 1;
                }
            } else if ['\n', ';', '&', '|'].contains(&c) || c.is_whitespace() {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                if c == '\n' || !c.is_whitespace() {
                    commands.push(std::mem::take(&mut words));
                }
                at += 1;
            } else {
                let end = self.end_of(at, 0);
                word.extend(&self.text[at..end]);
                at = end;
            }
        }
        words.push(word);
        commands.push(words);
        commands
    }
}

fn plain(word: &str) -> String {
    word.replace(['"', '\'', '`'], "")
}

fn is_git(word: &str) -> bool {
    let plain = plain(word).to_lowercase();
    let plain = plain.strip_suffix(".exe").unwrap_or(&plain);
    plain.rsplit(['/', '\\']).next() == Some("git") || plain.replace('\\', "") == "git"
}

/// `nested`: the command is itself the text of another, whose shell may have read a variable inside single quotes.
fn is_literal(path: &str, nested: bool) -> bool {
    let single = path.strip_prefix('\'').and_then(|rest| rest.strip_suffix('\'')).filter(|inside| !inside.contains('\''));
    if let Some(inside) = single {
        return !nested || !inside.contains(['$', '`']);
    }
    let is_quoted = path.starts_with('"');
    let has_escaped_space = path.contains("\\ ");
    !path.contains(EXPANDS) && !has_escaped_space && (is_quoted || !path.contains('(') && !path.starts_with(['~', '@']))
}

/// Whether the words after a `git` add or commit in a folder not written out.
fn acts_in_unwritten(words: &[String], nested: bool) -> bool {
    let mut words = words.iter();
    let mut is_unwritten = false;
    while let Some(word) = words.next() {
        let flag = plain(word);
        if !flag.starts_with('-') {
            let sub = flag.replace('\\', "").to_lowercase();
            return is_unwritten && ACTS.contains(&sub.trim_end_matches([')', '}']));
        }
        let (name, value) = match word.split_once('=').filter(|_| flag.starts_with("--")) {
            Some((name, value)) => (plain(name), value),
            None if GIT_VALUE_OPTIONS.contains(&flag.as_str()) => (flag, words.next().map_or("", String::as_str)),
            None => continue,
        };
        is_unwritten |= FOLDER_FLAGS.contains(&name.as_str()) && !is_literal(value, nested);
    }
    false
}

fn reads_unwritten(text: &str, shell: &str, nested: bool) -> bool {
    let escape = if shell == "powershell" { '`' } else { '\\' };
    let read = |text: &str| {
        let text: Vec<char> = text.chars().collect();
        let mut reader = Reader { text: &text, escape, inner: Vec::new() };
        let found = reader.commands().iter().any(|words| {
            let mut gits = words.iter().enumerate().filter(|(_, word)| is_git(word));
            gits.any(|(at, _)| acts_in_unwritten(&words[at + 1..], nested))
        });
        (found, reader.inner)
    };
    let (found, inner) = read(text);
    found || inner.iter().any(|text| read(text).0)
}

fn walk(command: &str, shell: &str, depth: usize) -> bool {
    let read = segments(command, shell);
    let nested = depth > 0;
    if reads_unwritten(&read.text, shell, nested) {
        return true;
    }
    let parts = if read.ambiguous() { blind_segments(command) } else { read.parts };
    parts.iter().any(|part| {
        reads_unwritten(&part.text, shell, nested)
            || depth < MAX_NESTING && command_runs(&part.text, shell).iter().any(|run| walk(&run.text, run.shell, depth + 1))
    })
}

/// Whether a `git add` or `git commit` of the command names its folder by anything but a literal path.
pub fn is_unwritten(command: &str, shell: &str) -> bool {
    let bare = command.replace(['"', '\'', '`', '\\'], "");
    bare.to_lowercase().contains("git") && FOLDER_FLAGS.iter().any(|flag| bare.contains(flag)) && walk(command, shell, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_not_written_out_is_found_wherever_the_call_stands() {
        let missed = |commands: &[&'static str], shell: &str| -> Vec<&'static str> { commands.iter().copied().filter(|command| !is_unwritten(command, shell)).collect() };
        let bash = [
            "git -C $R commit -m x",
            "git -C \"$R\" add a",
            "git -C \"${R:-a b}\" stage a",
            "git -C a -C $R commit",
            "git --git-dir=$R/.git commit",
            "git --git-dir \"$R/.git\" --work-tree a commit",
            "git --work-tree=\"$R\" add a",
            // One word, whatever stands inside it.
            "git -C $(pwd) commit",
            "git -C $( pwd ) commit",
            "git -C $(git rev-parse --show-toplevel) commit",
            "git -C \"$(git rev-parse --show-toplevel)\" commit",
            "git -C $(cd x; pwd) commit",
            "git -C \"$(cd \"a b\" && pwd)\" commit",
            "git -C $(echo ')' '(') commit",
            "git -C `cd x; pwd` commit",
            "git -C \"`pwd`\" commit",
            "echo '$(' && git -C $(pwd) commit",
            "(cd x; git -C $(cd y; pwd) commit)",
            "X=$(git -C $R commit -m x)",
            "X=\"$(git -C $R commit -m x)\"",
            // What the shell expands without a `$`.
            "git -C ~/a commit",
            "git -C rep* commit",
            "git -C rep? commit",
            "git -C 're'p* commit",
            "git -C 'a'$R'b' commit",
            "git -C [r]epo commit",
            "git -C {a,b} commit",
            "git -C @(a|b) commit",
            // Words another reading of the line would cut elsewhere.
            "git -C my\\ repo commit",
            "git -C \\\n $R commit",
            "git -c a=$(echo b c) -C $R commit",
            "\"git\" \"-C\" $R \"commit\"",
            "git.exe -C $R com\\mit",
            "true # don't\ngit -C $R commit",
            // Single quotes keep nothing from the shell around them.
            "bash -c \"git -C '$R' commit\"",
            "bash -c 'git -C $R commit'",
            "ls | xargs -I{} git -C {} commit -m x",
            // A text inside a substitution is not told from a command there.
            "git commit -m \"$(cat <<'EOF'\ndon't\ngit -C $R commit\nEOF\n)\"",
        ];
        assert_eq!(missed(&bash, "bash"), [""; 0]);
        let power = ["git -C $R commit", "git -C (Get-Location) commit", "git -C (Join-Path a b) commit", "git -C \"$R\" add a", "git -C `\n $R commit"];
        assert_eq!(missed(&power, "powershell"), [""; 0]);
    }

    #[test]
    fn a_literal_folder_and_a_call_that_does_not_act_are_left_alone() {
        let bash = [
            "git commit -am x",
            "git -C a commit -m \"$(date)\"",
            "git -C 'a $b `c` (d) *' commit",
            "git -C \"C:/Program Files (x86)/a\" commit",
            "git -C D:/a/b add \"$F\"",
            "git --git-dir=a/.git --work-tree='a' commit",
            "git commit -C $SHA",
            "git -C $R status && git commit -m x",
            "git -C \"$(pwd)\" log --grep commit",
            "git -C $R remote add origin x",
            "git commit -m 'as git -C $R commit does'",
            "git commit -F - <<'EOF'\ngit -C $R commit\nEOF",
            "git commit -m \"$(cat <<'EOF'\ndon't (use\ngit -C a commit\nEOF\n)\"",
            "true # git -C $R commit",
        ];
        let found: Vec<&str> = bash.into_iter().filter(|command| is_unwritten(command, "bash")).collect();
        assert_eq!(found, [""; 0]);
        assert!(!is_unwritten("git -C D:\\a\\b commit -m $m", "powershell"));
    }

    #[test]
    fn many_brackets_are_read_to_the_end() {
        assert!(!reads_unwritten(&format!("git -C a commit {}", "(".repeat(100_000)), "bash", false));
    }
}

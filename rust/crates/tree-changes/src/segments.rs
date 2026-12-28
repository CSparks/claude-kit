//! A rough cut of a shell line into its commands: enough to see each command's first word and where output goes. A wrong
//! cut gives a first word nobody listed, so the call is compared; it never hides one.

/// Stands in a word where a command substitution's output goes.
pub const COMPUTED: char = '\u{1}';
/// Stands for a `$` that quoting or an escape keeps the shell from reading as a variable.
pub const LITERAL: char = '\u{2}';
/// The open quote of `$'…'`, where a backslash escapes.
const ANSI: char = '$';

/// One command of the line: its words without quotes, and the targets of its `>` and `>>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Segment {
    pub words: Vec<String>,
    pub targets: Vec<String>,
    /// The command starts the line or follows `;` or a newline, and no pipe, `||`, `&` or subshell ends it.
    pub sequenced: bool,
    /// The words, by place, that hold an unquoted brace or glob character: the shell may make other words of them.
    pub globbed: Vec<usize>,
}

#[derive(Default)]
struct Open {
    segment: Segment,
    word: Option<String>,
    /// The word being read is the target of a redirect.
    target: bool,
    /// The word being read is the file behind `<`: the shell reads it, so it is no word of the command.
    input: bool,
    /// The word being read holds an unquoted brace or glob character.
    glob: bool,
    quote: Option<char>,
    /// The character that ends this command when it stands inside another.
    closer: Option<char>,
}

impl Open {
    fn push(&mut self, c: char) {
        self.word.get_or_insert_with(String::new).push(c);
    }

    fn end_word(&mut self) {
        if let Some(word) = self.word.take() {
            if std::mem::take(&mut self.input) {
                self.glob = false;
                return;
            }
            if std::mem::take(&mut self.glob) && !self.target {
                self.segment.globbed.push(self.segment.words.len());
            }
            let list = if std::mem::take(&mut self.target) { &mut self.segment.targets } else { &mut self.segment.words };
            list.push(word);
        }
    }

    /// Ends the command; `sequenced` when it stands in the line's own sequence on both sides.
    fn end_segment(&mut self, out: &mut Vec<Segment>, sequenced: bool) {
        self.end_word();
        self.input = false;
        let segment = std::mem::take(&mut self.segment);
        if segment != Segment::default() {
            out.push(Segment { sequenced, ..segment });
        }
    }
}

struct Heredoc {
    end: String,
    /// An unquoted end word: the shell runs the substitutions in the body.
    runs: bool,
}

/// The heredoc opened at `at` (just past `<<`).
fn heredoc(text: &[char], at: usize) -> Heredoc {
    let word = text[at..].iter().skip_while(|c| matches!(c, '-' | ' ')).take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '&' | '|' | ')' | '>'));
    let quoting = |c: &char| matches!(c, '\'' | '"' | '\\');
    Heredoc { end: word.clone().filter(|c| !quoting(c)).collect(), runs: !word.clone().any(quoting) }
}

/// Where the line after the heredoc bodies in `open` starts, `at` being the newline before the first body, and true
/// when a body runs a command.
fn past_bodies(text: &[char], mut at: usize, open: &mut Vec<Heredoc>) -> (usize, bool) {
    let mut ran = false;
    for body in open.drain(..) {
        loop {
            let from = at + 1;
            if from >= text.len() {
                return (text.len(), ran);
            }
            let len = text[from..].iter().take_while(|&&c| c != '\n').count();
            let line: String = text[from..from + len].iter().collect();
            at = from + len;
            if line.trim() == body.end {
                break;
            }
            ran |= body.runs && (line.contains("$(") || line.contains('`'));
        }
    }
    (at + 1, ran)
}

/// The commands of `command`, those inside `$( )` and backticks included.
pub fn segments(command: &str, powershell: bool) -> Vec<Segment> {
    let text: Vec<char> = command.replace("\r\n", "\n").chars().collect();
    let escape = if powershell { '`' } else { '\\' };
    let mut out = Vec::new();
    let mut outer: Vec<Open> = Vec::new();
    let mut here = Open::default();
    let mut heredocs = Vec::new();
    // What stood before the command being read: `;` for the line's start, a `;` or a newline.
    let mut before = ';';
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        let next = text.get(i + 1).copied();
        i += 1;
        let literal = |c: char| if c == '$' { LITERAL } else { c };
        if here.quote == Some('\'') {
            if c == '\'' { here.quote = None } else { here.push(literal(c)) }
            continue;
        }
        if here.quote == Some(ANSI) {
            match (c, next) {
                ('\'', _) => here.quote = None,
                ('\\', Some(next)) => {
                    match next {
                        'n' => here.push('\n'),
                        't' => here.push('\t'),
                        '\'' | '"' | '\\' => here.push(next),
                        // Another escape can spell any character, so what the word holds is not known.
                        _ => here.push(COMPUTED),
                    }
                    i += 1;
                }
                _ => here.push(literal(c)),
            }
            continue;
        }
        if c == '$' && next == Some('\'') && here.quote.is_none() && !powershell {
            here.quote = Some(ANSI);
            here.word.get_or_insert_with(String::new);
            i += 1;
            continue;
        }
        // Double quotes keep a backslash that stands before an ordinary character.
        let kept = !powershell && here.quote == Some('"') && !next.is_some_and(|next| "$`\"\\\n".contains(next));
        if c == escape && !kept {
            if let Some(next) = next {
                if next != '\n' {
                    here.push(literal(next));
                }
                i += 1;
            }
            continue;
        }
        let closes = here.closer == Some(c) && here.quote.is_none();
        if closes {
            here.end_segment(&mut out, false);
            here = outer.pop().unwrap_or_default();
            here.push(COMPUTED);
            before = '(';
            continue;
        }
        if (c == '$' && next == Some('(')) || (c == '`' && !powershell) {
            let closer = if c == '$' { ')' } else { '`' };
            i += usize::from(c == '$');
            outer.push(std::mem::replace(&mut here, Open { closer: Some(closer), ..Open::default() }));
            before = '(';
            continue;
        }
        if here.quote == Some('"') {
            if c == '"' { here.quote = None } else { here.push(c) }
            continue;
        }
        match c {
            '"' | '\'' => {
                here.quote = Some(c);
                here.word.get_or_insert_with(String::new);
            }
            '\n' => {
                here.end_word();
                // A newline after `&&`, `||` or a pipe goes on with that list.
                let ends_one = here.segment != Segment::default();
                here.end_segment(&mut out, before == ';');
                if ends_one || !matches!(before, '&' | '|') {
                    before = ';';
                }
                let ran;
                (i, ran) = past_bodies(&text, i - 1, &mut heredocs);
                if ran {
                    out.push(Segment { words: vec![COMPUTED.to_string()], ..Segment::default() });
                }
            }
            '#' if here.word.is_none() => i += text[i..].iter().take_while(|&&c| c != '\n').count(),
            '<' if next == Some('<') && text.get(i + 1) == Some(&'<') => {
                here.end_word();
                i += 2;
            }
            '<' if next == Some('<') => {
                heredocs.push(heredoc(&text, i + 1));
                here.end_word();
                i += 1;
            }
            // `<(` runs a command and `<>` writes: both are read on as before.
            '<' if !powershell && !matches!(next, Some('(' | '>')) => {
                if here.word.as_ref().is_some_and(|word| word.chars().all(|c| c.is_ascii_digit())) {
                    here.word = None;
                }
                here.end_word();
                i += usize::from(next == Some('&'));
                here.input = true;
            }
            '>' => {
                // The number or `&` before it names a stream.
                if here.word.as_ref().is_some_and(|word| word.chars().all(|c| c.is_ascii_digit())) {
                    here.word = None;
                }
                here.end_word();
                i += text[i..].iter().take_while(|c| matches!(c, '>' | '|')).count();
                if text.get(i) == Some(&'&') {
                    here.push('&');
                    i += 1;
                }
                here.target = true;
            }
            '&' if next == Some('>') => {}
            ';' | '|' | '&' | '(' | ')' => {
                let goes_on = c == ';' || (c == '&' && text.get(i) == Some(&'&'));
                here.end_segment(&mut out, goes_on && before == ';');
                before = c;
            }
            c if c.is_whitespace() => here.end_word(),
            c => {
                here.glob |= matches!(c, '{' | '}' | '*' | '?' | '[');
                here.push(c);
            }
        }
    }
    while let Some(up) = outer.pop() {
        here.end_segment(&mut out, false);
        here = up;
    }
    here.end_segment(&mut out, before == ';');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leads(command: &str) -> Vec<String> {
        segments(command, false).into_iter().filter_map(|s| s.words.into_iter().next()).collect()
    }

    #[test]
    fn a_line_is_cut_at_its_operators_and_not_inside_quotes() {
        assert_eq!(leads("cd a && cargo test 2>&1 | grep -E 'x|y; z' ; echo \"a && b\""), ["cd", "cargo", "grep", "echo"]);
        assert_eq!(leads("( sed -i s/a/b/ x ) # rm y\nls"), ["sed", "ls"]);
    }

    #[test]
    fn a_command_inside_another_is_its_own_and_the_outer_one_goes_on() {
        assert_eq!(leads("echo \"n $(python x.py | head -1) done\" more"), ["python", "head", "echo"]);
        assert_eq!(leads("x=`git log -1` ls"), ["git", "x=\u{1}"]);
    }

    #[test]
    fn a_heredoc_body_is_no_command() {
        assert_eq!(leads("cat > a.txt <<'EOF'\nrm -rf /\nEOF\nls"), ["cat", "ls"]);
        assert_eq!(leads("python - <<EOF\nprint(1)\nEOF"), ["python"]);
    }

    #[test]
    fn a_file_read_through_the_shell_is_no_word_of_the_command() {
        let words = |command: &str| segments(command, false).into_iter().map(|s| s.words.join(",")).collect::<Vec<_>>();
        assert_eq!(words("< a.txt sed -n 1p 0< b <&3"), ["sed,-n,1p"]);
        assert_eq!(words("t notes T \"$(< n.md)\""), ["t,notes,T,\u{1}"]);
        assert_eq!(words("cat < ; rm x"), ["cat", "rm,x"]);
        assert_eq!(leads("diff <(ls) <> f"), ["diff", "ls", "<"]);
    }

    #[test]
    fn redirect_targets_are_apart_from_the_words() {
        let cut = &segments("cat a 2>/dev/null >> \"b c.rs\" 2>&1", false)[0];
        assert_eq!((cut.words.join(","), cut.targets.join(",")), ("cat,a".into(), "/dev/null,b c.rs,&1".into()));
        assert_eq!(segments("make &> x.log", false)[0].targets, ["x.log"]);
    }
}

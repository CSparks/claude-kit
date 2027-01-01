//! Why the reading of a line ended before its end.

/// Every early end of the reader names one of these; there is no other way to end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// A quote, bracket or statement is left open to the end of the text, so bash runs nothing from its line on.
    Torn,
    /// Substitutions or groups stand deeper in each other than is read.
    Deep,
    /// The words are another shell's.
    OtherShell,
    /// A character that is neither a blank to bash nor plain text.
    Character,
    /// An escape in a `$'...'` string that bash may read in more than one way.
    Spelling,
    /// A statement, bracket or operator that is not on the list of forms read.
    Form,
    /// A `{a,b}` or a `*`, `?` or `[` in a word that it may turn into a command.
    Words,
    /// A `${...}` that is not on the list of those read, or several whose texts may or may not stand in the line.
    Expansion,
    /// A heredoc without its end, or one whose text starts in the middle of another construct.
    Heredoc,
    /// A comment inside brackets that holds a quote or a bracket.
    Comment,
    /// A backtick substitution that leaves open what it opens.
    Backticks,
    /// The line written anew is still in doubt.
    Quoting,
}

/// Whether bash may run commands that no reading of a line gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hides {
    Nothing,
    /// Only where the line names them.
    NamedCommands,
    AnyCommand,
}

impl Stop {
    /// What a check that refuses commands has to take the line for. Another shell's line is judged by the lines above
    /// the doubt alone.
    pub fn hides(self) -> Hides {
        match self {
            Stop::Torn | Stop::OtherShell => Hides::Nothing,
            Stop::Deep => Hides::NamedCommands,
            Stop::Character | Stop::Spelling | Stop::Form | Stop::Words | Stop::Expansion => Hides::AnyCommand,
            Stop::Heredoc | Stop::Comment | Stop::Backticks | Stop::Quoting => Hides::AnyCommand,
        }
    }

    /// What a refusal says of it.
    pub fn message(self) -> &'static str {
        match self {
            Stop::Torn => "A quote, bracket or statement in it is never closed.",
            Stop::Deep => "Its substitutions stand deeper in each other than is read: write them one after the other.",
            Stop::Spelling => "A $'...' string in it holds an escape that cannot be read for certain: write the character itself.",
            Stop::Character => "It holds a control character or an unusual blank outside quotes: write a plain space, and end lines without a carriage return.",
            Stop::Form => "It holds a case statement, a coproc, a bracket or an operator in a form that is not read for certain: use if and plain patterns, or put the code in a scratchpad file.",
            Stop::Words => "A {a,b} or a wildcard in it may write a command: write the words out.",
            Stop::Expansion => "A ${...} in it is not read for certain: set the variable on a line of its own.",
            Stop::Heredoc => "The end of a heredoc in it cannot be told for certain: write its end mark alone on a line, and start it on a line of its own.",
            Stop::Comment => "A comment inside brackets holds a quote or a bracket: take the comment out.",
            Stop::Backticks => "A backtick substitution in it leaves a quote or bracket open: write $(...).",
            Stop::OtherShell | Stop::Quoting => "Its quoting cannot be read for certain: put the code in a scratchpad file.",
        }
    }
}

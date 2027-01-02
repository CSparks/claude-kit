//! The rule register of the kit: every tooling and process rule once, one row each in `docs/rules/register.tsv`, and the
//! full text of each under its id in `docs/rules/topics/<topic>.md`. What a session, an agent or an agent definition
//! carries is made from it ([`render`]); a rule comes in through [`add`].
//!
//! Tier 1 stands at every start. Tier 2 is shown once, when an act it names begins. Tier 3 is looked up with `q rules`.

pub mod add;
pub mod render;
pub mod shown;
mod topics;

use kit_base::jspath::{self, Style};
use kit_base::local_files;

use crate::frameworks::dispatch_readonly::read_only_type;
use crate::frameworks::frameworks::frameworks_for;
use crate::tickets::model_tag::Definitions;

pub use topics::{read_topics, Topic};

pub const REGISTER: &str = "docs/rules/register.tsv";
pub const TOPICS: &str = "docs/rules/topics";
pub const COLUMNS: &str = "id\ttier\ttopic\tproject\tact\treader\tgate\tsource\tline";
/// What a cell without a value holds.
pub const NONE: &str = "-";
const FRAMEWORK: &str = "rapid-game";
/// The engine a game here may use without a framework of the kit.
const ENGINE: &str = "bevy";
/// It writes patches with no writing tool, so its tools do not say that it writes.
const PATCH_WORKER: &str = "patch-worker";

/// Names of a small closed set, as the register writes them.
macro_rules! named {
    ($(#[$about:meta])* $name:ident { $($(#[$each:meta])* $value:ident = $text:literal,)+ }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($(#[$each])* $value,)+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$value,)+];

            pub fn name(self) -> &'static str {
                match self { $($name::$value => $text,)+ }
            }

            pub fn parse(text: &str) -> Result<$name, String> {
                let known = || $name::ALL.iter().map(|one| one.name()).collect::<Vec<_>>().join(", ");
                $name::ALL.iter().copied().find(|one| one.name() == text).ok_or_else(|| format!("'{text}' is none of {}", known()))
            }
        }
    };
}

named! {
    /// A kind of work whose beginning a hook sees.
    Act {
        /// A file is written.
        Edit = "edit",
        /// A file of the kit itself is written.
        KitEdit = "kit-edit",
        /// A build or a test is run.
        Build = "build",
        /// git changes or moves history.
        Commit = "commit",
        /// An agent that writes ends its turn.
        Finish = "finish",
        /// Analysis is asked for, or is the agent's own job.
        Analysis = "analysis",
        /// An agent is started.
        Dispatch = "dispatch",
        /// A questionnaire is asked or asked for.
        Question = "question",
        /// An agent's report arrives.
        Report = "report",
        /// Something is written to the store.
        Record = "record",
        /// A kit bug, kit feature or process failure is filed.
        Fault = "fault",
        /// A hook refused a call.
        Block = "block",
        /// A message arrives between 11 PM and 9 AM.
        Night = "night",
        /// Time or frame rate is measured.
        Measure = "measure",
        /// A program is started.
        Run = "run",
        /// A picture is looked at, or an asset is talked about.
        Picture = "picture",
        /// Work is handed to him to try.
        HandOff = "hand-off",
    }
}

named! {
    /// Who a rule is for.
    Reader {
        Main = "main",
        Writer = "writer",
        ReadOnly = "read-only",
    }
}

named! {
    /// The projects a rule holds in.
    Kind {
        Any = "any",
        /// It uses a framework of the kit or the engine of one.
        Game = "game",
        RapidGame = "rapid-game",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub id: String,
    pub tier: u8,
    pub topic: String,
    pub project: Kind,
    /// Of a rule of tier 2 alone.
    pub acts: Vec<Act>,
    pub readers: Vec<Reader>,
    /// The checks that enforce it, "-" for none.
    pub gate: String,
    /// The rulings or tickets it comes from.
    pub source: String,
    pub line: String,
}

fn cells<T>(text: &str, parse: fn(&str) -> Result<T, String>) -> Result<Vec<T>, String> {
    if text == NONE {
        return Ok(Vec::new());
    }
    text.split(',').map(parse).collect()
}

impl Rule {
    pub fn parse(row: &str) -> Result<Rule, String> {
        let found: Vec<&str> = row.split('\t').collect();
        let [id, tier, topic, project, acts, readers, gate, source, line] = found[..] else {
            return Err(format!("{} cells, not {}", found.len(), COLUMNS.split('\t').count()));
        };
        if [id, topic, gate, source, line].iter().any(|cell| cell.trim().is_empty() || *cell != cell.trim()) {
            return Err("an empty cell, or one with a space at its end".to_string());
        }
        let tier = tier.parse::<u8>().ok().filter(|tier| (1..=3).contains(tier)).ok_or_else(|| format!("tier '{tier}' is none of 1, 2, 3"))?;
        let acts = cells(acts, Act::parse)?;
        if acts.is_empty() == (tier == 2) {
            return Err("a rule of tier 2 names the acts that show it, and no other does".to_string());
        }
        let readers = if readers == "all" { Reader::ALL.to_vec() } else { cells(readers, Reader::parse)? };
        if readers.is_empty() {
            return Err("it names no reader".to_string());
        }
        let owned = str::to_string;
        Ok(Rule { id: owned(id), tier, topic: owned(topic), project: Kind::parse(project)?, acts, readers, gate: owned(gate), source: owned(source), line: owned(line) })
    }

    pub fn row(&self) -> String {
        let joined = |names: Vec<&str>| if names.is_empty() { NONE.to_string() } else { names.join(",") };
        let readers = if self.readers.len() == Reader::ALL.len() { "all".to_string() } else { joined(self.readers.iter().map(|one| one.name()).collect()) };
        let acts = joined(self.acts.iter().map(|act| act.name()).collect());
        let tier = self.tier.to_string();
        [&self.id, &tier, &self.topic, self.project.name(), &acts, &readers, &self.gate, &self.source, &self.line].join("\t")
    }

    pub fn is_for(&self, reader: Reader) -> bool {
        self.readers.contains(&reader)
    }

    /// Shown at the start of none and at the beginning of these acts.
    pub fn is_shown_by(&self, acts: &[Act]) -> bool {
        self.acts.iter().any(|act| acts.contains(act))
    }
}

/// Every rule, in the order of the file: by topic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Register {
    pub rules: Vec<Rule>,
}

impl Register {
    /// An `Err` names the line; the list is never partial.
    pub fn parse(text: &str) -> Result<Register, String> {
        let mut rows = text.lines();
        if rows.next() != Some(COLUMNS) {
            return Err("its first line does not name the columns".to_string());
        }
        let mut rules: Vec<Rule> = Vec::new();
        for (at, row) in rows.enumerate().filter(|(_, row)| !row.is_empty()) {
            let rule = Rule::parse(row).map_err(|why| format!("line {}: {why}", at + 2))?;
            if rules.iter().any(|one| one.id == rule.id) {
                return Err(format!("line {}: '{}' is there twice", at + 2, rule.id));
            }
            rules.push(rule);
        }
        if rules.is_empty() {
            return Err("it holds no rule".to_string());
        }
        Ok(Register { rules })
    }

    /// The register of the kit at `kit_root`.
    pub fn read(kit_root: &str) -> Result<Register, String> {
        let path = at(kit_root, REGISTER);
        let bytes = local_files::read(&path).map_err(|error| format!("{path}: {error}"))?;
        Register::parse(&String::from_utf8_lossy(&bytes)).map_err(|why| format!("{path}: {why}"))
    }

    pub fn text(&self) -> String {
        std::iter::once(COLUMNS.to_string()).chain(self.rules.iter().map(Rule::row)).map(|row| format!("{row}\n")).collect()
    }

    /// The topics in the order of the file.
    pub fn topics(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        for rule in &self.rules {
            if !names.contains(&rule.topic.as_str()) {
                names.push(&rule.topic);
            }
        }
        names
    }
}

/// A file of the kit by its path from the root.
pub fn at(kit_root: &str, below: &str) -> String {
    jspath::join(Style::native(), &[kit_root, below])
}

/// What the rules of a project kind hold for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Project {
    pub is_game: bool,
    pub uses_rapid_game: bool,
}

impl Project {
    pub fn of(root: &str, kit_root: &str) -> Project {
        let frameworks = frameworks_for(root, &at(kit_root, "frameworks"));
        let names_engine = || local_files::read(&at(root, "Cargo.toml")).is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(ENGINE));
        Project { is_game: !frameworks.is_empty() || names_engine(), uses_rapid_game: frameworks.iter().any(|one| one.name.as_deref() == Some(FRAMEWORK)) }
    }

    pub fn holds(&self, kind: Kind) -> bool {
        match kind {
            Kind::Any => true,
            Kind::Game => self.is_game,
            Kind::RapidGame => self.uses_rapid_game,
        }
    }
}

/// The kind of reader an agent type is. An unknown type is a writer, which is told more.
pub fn reader_of(definitions: &Definitions, root: &str, agent_type: &str) -> Reader {
    let is_patch_worker = agent_type.rsplit(':').next() == Some(PATCH_WORKER);
    if !is_patch_worker && read_only_type(definitions, root, agent_type) { Reader::ReadOnly } else { Reader::Writer }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: &str = "push\t2\tgit\tany\tcommit,edit\tmain,writer\t-\tKIT-D203\tA push `a|b` waits.";

    #[test]
    fn a_row_reads_back_as_it_was_written() {
        let rule = Rule::parse(ROW).unwrap();
        assert_eq!((rule.row().as_str(), rule.acts.as_slice()), (ROW, &[Act::Commit, Act::Edit][..]));
        assert!(rule.is_for(Reader::Writer) && !rule.is_for(Reader::ReadOnly) && rule.is_shown_by(&[Act::Edit]));
        let all = Rule::parse("a\t1\tgit\tgame\t-\tall\t-\tnot checked\tx").unwrap();
        assert_eq!((all.readers.len(), all.row().contains("\tall\t")), (Reader::ALL.len(), true));
    }

    #[test]
    fn a_row_that_cannot_be_read_is_never_left_out() {
        for (wrong, why) in [
            (ROW.replace("\t2\t", "\t4\t"), "tier"),
            (ROW.replace("commit,edit", "-"), "names the acts"),
            (ROW.replace("\t2\t", "\t1\t"), "names the acts"),
            (ROW.replace("commit,edit", "comit"), "none of edit"),
            (ROW.replace("main,writer", "-"), "no reader"),
            (ROW.replace("KIT-D203", ""), "empty cell"),
            (ROW.replace("\tany", ""), "8 cells"),
        ] {
            let said = Register::parse(&format!("{COLUMNS}\n{wrong}\n")).unwrap_err();
            assert!(said.starts_with("line 2: ") && said.contains(why), "{said}");
        }
        assert!(Register::parse(&format!("{COLUMNS}\n{ROW}\n{ROW}\n")).unwrap_err().contains("twice"));
        assert!(Register::parse(COLUMNS).is_err() && Register::parse(ROW).is_err());
    }
}

//! What each verb takes, printed when a call misses a word.

/// The line `t --help` prints.
pub const ALL: &str = include_str!("usage.txt");

pub const STATUS: &str = "usage: t status <id> <state> [--human] [--note \"…\"] [--fixed-commit <sha>]";
pub const CRITERION: &str = "usage: t criterion <id> \"<text>\"";
pub const FILES: &str = "usage: t files <id> <path...> [--add | --remove]   (without a flag the list becomes exactly these paths)";
pub const COMMENT: &str = "usage: t comment <id> \"<text>\" | --file <path> [--author <who>]";
pub const ACK: &str = "usage: t ack <id>#<comment-ordinal> --agent <name>";
pub const NOTE: &str = "usage: t note \"<title>\" [--body \"<text>\" | --file <path>] [--links A,B]";
pub const EPIC: &str = "usage: t epic \"<title>\" [--body \"<text>\" | --file <path>] [--priority <p>] [--links A,B]";
pub const REQUEST: &str = "usage: t request \"<title>\" [--body \"<text>\" | --file <path>] [--priority <p>] [--links A,B]";
pub const QUESTION: &str = "usage: t question \"<question>\" [--body \"<detail>\" | --file <path>] [--answerable-by chris|claude]";
pub const NOTES: &str = "usage: t notes <id> \"<prose>\" | --file <path>";
pub const EDIT: &str = "usage: t edit <id> --section Description|Plan|Notes|Body --file <path>";
pub const SESSION: &str = "usage: t session \"<text>\" | --file <path> [--append] | --replace --file <path> | --fix \"<old>\" \"<new>\" [--all] | --drop \"<text>\"";

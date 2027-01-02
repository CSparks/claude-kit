//! What each verb takes, printed when a call misses a word.

/// The line `t --help` prints.
pub const ALL: &str = include_str!("usage.txt");

pub const STATUS: &str = "usage: t status <id> <state> [--human] [--note \"…\"] [--fixed-commit <sha>]";
pub const CRITERION: &str = "usage: t criterion <id> \"<text>\"";
pub const FILES: &str = "usage: t files <id> <path...> [--add | --remove]   (without a flag the list becomes exactly these paths)";
pub const COMMENT: &str = "usage: t comment <id> \"<text>\" | --file <path> [--author <who>]";
pub const ACK: &str = "usage: t ack <id>#<comment-ordinal> --agent <name>";
pub const ASKED: &str = "usage: t asked <id> [--note <capture file or text>]";
pub const ASK: &str = "usage: t ask <Q-id> [--session <name>] | t resolve <Q-id> \"<answer>\" [--by <who>]";
pub const MOVE: &str = "usage: t move <id> <repo-path>";
pub const RED_BY_DESIGN: &str = "usage: t red-by-design add <test> --decided-by <id,...> --reason \"<one line>\" [--owner <who>|unsigned] (adds, or renews the date) | remove <test> | list";
pub const CONFIG: &str = "usage: t config get <dotted.key> | t config set <dotted.key> <value>… (several values make a list; e.g. broker.affected.conformance \"cargo t -p game --test conformance\")";
pub const NOTE: &str = "usage: t note \"<title>\" [--body \"<text>\" | --file <path>] [--links A,B]";
pub const EPIC: &str = "usage: t epic \"<title>\" [--body \"<text>\" | --file <path>] [--priority <p>] [--links A,B]";
pub const REQUEST: &str = "usage: t request \"<title>\" [--body \"<text>\" | --file <path>] [--priority <p>] [--links A,B]";
pub const QUESTION: &str = "usage: t question \"<question>\" [--body \"<detail>\" | --file <path>] [--answerable-by chris|claude]";
pub const NOTES: &str = "usage: t notes <id> \"<prose>\" | --file <path>";
pub const EDIT: &str = "usage: t edit <id> --section Description|Plan|Notes|Body --file <path>";
pub const SIGN: &str = "usage: t sign <decision-id> <ticket-id...>: mark the tickets a decision signed (t decide --signs <ids> does it when recording)";
pub const DECIDE: &str = "usage: t decide --file <draft.md> [--from <inbox-id,...>] [--ticket <id> | --no-work \"<why>\"] [--supersedes <id,...>] [--signs <ticket,...>] [--not-dup <id,...>]";
pub const REVISE: &str = "usage: t revise <decision-id> [--status-to <state>] [--summary \"<text>\"] [--promoted \"<KIT-D###|RG-D###|none (why)>\"] [--supersedes <id,...>] [--amends <KEY-D####N,...>] [--drop-supersedes <id,...|all>] [--file <draft.md>]";
pub const RULE: &str = "usage: t rule \"<what to do, one line>\" --id <name> --topic <topic> --source <decision-id,...> [--act <act,...>: shown when that work begins; without it the rule is looked up] [--tier 1: only what applies to nearly every turn, refused when tier 1 is full] [--project any|game|rapid-game] [--reader main,writer,read-only] [--gate <check-id>] [--file <full text.md>] [--not-dup <id>] | t rule --sync [--check]: make the files that carry the rules new, or say which are old   (q rules lists the topics)";
pub const SESSION:&str = "usage: t session \"<text>\" | --file <path> [--append] | --replace --file <path> | --fix \"<old>\" \"<new>\" [--all] | --drop \"<text>\"";

//! Whether Windows has a firewall rule for a program. It asks the user about one that listens on every address and has none; a
//! rule that allows and one that blocks both keep the question away, and connections inside the machine pass either way.
#![allow(dead_code)]

use kit_base::exec::run_status;
use kit_base::Env;

/// What a copy of this program answers to `version`: raised when it changes, so that an older one is replaced.
pub const VERSION: &str = "1";
/// The end of a run that listened nowhere, as there is no rule.
pub const NO_RULE: u8 = 3;
const RULES: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
/// The parts of a rule that narrow it to some ports, addresses, networks, users or services.
const NARROWING: [&str; 12] = ["LPort", "RPort", "LA4", "RA4", "LA6", "RA6", "Profile", "If", "IFType", "Svc", "LUAuth", "RUAuth"];
const TCP: &str = "Protocol=6";

/// Whether the rule in `line` holds for every TCP listener of `program`.
fn covers(line: &str, program: &str) -> bool {
    let parts: Vec<&str> = line.split('|').collect();
    let has = |part: &str| parts.contains(&part);
    let is_narrow = parts.iter().filter_map(|part| part.split_once('=')).any(|(name, _)| NARROWING.iter().any(|narrow| name.starts_with(narrow)));
    let is_other_protocol = parts.iter().any(|part| part.starts_with("Protocol=") && *part != TCP);
    let names_it = parts.iter().filter_map(|part| part.strip_prefix("App=")).any(|app| app.eq_ignore_ascii_case(program));
    has("Active=TRUE") && has("Dir=In") && names_it && !is_narrow && !is_other_protocol
}

pub fn is_there(program: &str) -> bool {
    !cfg!(windows) || run_status("reg", &["query", RULES], ".", &Env::from_process()).out.lines().any(|line| covers(line, program))
}

/// What an administrator runs once. It lets nothing in from outside: the tests connect inside the machine alone.
pub fn command(program: &str) -> String {
    format!("New-NetFirewallRule -DisplayName 'claude-kit test listener' -Direction Inbound -Program '{program}' -Action Block")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_rule_for_every_tcp_listener_of_the_program_keeps_the_question_away() {
        const PROGRAM: &str = r"C:\Users\A B\claude-kit\listener.exe";
        let rule = |more: &str| format!(r"    {{1}}    REG_SZ    v2.33|Action=Block|Active=TRUE|Dir=In{more}|App=c:\users\a b\claude-kit\LISTENER.exe|Name=x|");
        assert!(covers(&rule(""), PROGRAM) && covers(&rule("|Protocol=6"), PROGRAM));
        for narrow in ["|Protocol=17", "|Protocol=6|LPort=80", "|Profile=Private|Profile=Public", "|RA4=LocalSubnet"] {
            assert!(!covers(&rule(narrow), PROGRAM), "{narrow}");
        }
        assert!(!covers(&rule("").replace("TRUE", "FALSE"), PROGRAM));
        assert!(!covers(&rule("").replace("Dir=In", "Dir=Out"), PROGRAM));
        assert!(!covers(&rule(""), r"C:\listener.exe"));
    }
}

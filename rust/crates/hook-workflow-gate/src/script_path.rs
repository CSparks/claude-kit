//! Which `scriptPath` is never opened: one on a network share or naming a device. Opening it can reach another machine
//! or never end, and nothing stops a running check.

/// Windows file names that are devices in any folder.
const DEVICES: &[&str] = &["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9"];

/// Judged from the text alone, before any file call.
pub fn is_network_or_device(path: &str, windows: bool) -> bool {
    let separator = |c: char| c == '/' || (windows && c == '\\');
    let mut start = path.chars();
    // `//server/share`, `\\server\share`, `\\.\device` and `\\?\…`.
    if start.next().is_some_and(separator) && start.next().is_some_and(separator) {
        return true;
    }
    if windows {
        let name = path.rsplit(separator).next().unwrap_or("");
        let name = name.trim_end_matches([' ', '.', ':']).to_ascii_lowercase();
        return DEVICES.contains(&name.as_str());
    }
    path.starts_with("/dev/") || path.starts_with("/proc/")
}

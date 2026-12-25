//! Which processes hold a file open. A call's output goes to a file of its own, so they are the shell of that call and
//! what it started, whatever their command lines say.

#[cfg(windows)]
pub fn holders_of(file: &str, _cwd: &str, _env: &kit_base::Env) -> Result<Vec<u32>, String> {
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::null;
    use windows_sys::Win32::System::RestartManager::{RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY, RM_PROCESS_INFO};

    /// Far more than one shell call starts; a longer list is refused, not cut.
    const MOST: usize = 256;
    let path: Vec<u16> = std::ffi::OsStr::new(file).encode_wide().chain([0]).collect();
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    let mut session = 0;
    let mut found: Vec<RM_PROCESS_INFO> = Vec::with_capacity(MOST);
    let (mut needed, mut count, mut why) = (0u32, MOST as u32, 0u32);
    // SAFETY: every pointer is to a live local of the size the call is told, and the session is ended on each path.
    let code = unsafe {
        let started = RmStartSession(&mut session, 0, key.as_mut_ptr());
        if started != 0 {
            return Err(format!("the holders of {file} are not known: error {started}"));
        }
        let mut code = RmRegisterResources(session, 1, [path.as_ptr()].as_ptr(), 0, null(), 0, null());
        if code == 0 {
            code = RmGetList(session, &mut needed, &mut count, found.as_mut_ptr(), &mut why);
        }
        if code == 0 {
            found.set_len((count as usize).min(MOST));
        }
        RmEndSession(session);
        code
    };
    if code == 0 { Ok(found.iter().map(|p| p.Process.dwProcessId).collect()) } else { Err(format!("the holders of {file} are not known: error {code}")) }
}

#[cfg(not(windows))]
pub fn holders_of(file: &str, cwd: &str, env: &kit_base::Env) -> Result<Vec<u32>, String> {
    use kit_base::runner::{run_program, Program};
    let ran = run_program(&Program { program: "lsof", args: &["-t", "--", file], cwd, env, stdin: None, limit_ms: Some(10_000) });
    let listed: Vec<u32> = String::from_utf8_lossy(&ran.stdout).lines().filter_map(|line| line.trim().parse().ok()).collect();
    // It exits 1 for a file nothing holds, and says more on stderr when it failed.
    let whole = ran.succeeded() || (ran.ending == kit_base::runner::Ending::Exited(Some(1)) && listed.is_empty() && ran.stderr.is_empty());
    if whole { Ok(listed) } else { Err(format!("the holders of {file} are not known: lsof {:?}", ran.ending)) }
}

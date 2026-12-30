//! The command lines of the running programs of one name, read from Windows itself: no program is started.

use std::mem::size_of;

use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, UNICODE_STRING};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

/// The longest command line and the header before it.
const LINE_BYTES: usize = u16::MAX as usize + 1 + size_of::<UNICODE_STRING>();

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was checked when it was opened and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

fn pids_of(name: &str) -> Option<Vec<u32>> {
    // SAFETY: the entry states its own size, and the snapshot outlives its use.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let snapshot = Handle(snapshot);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut pids = Vec::new();
        let mut found = Process32FirstW(snapshot.0, &mut entry);
        while found != 0 {
            let end = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case(name) {
                pids.push(entry.th32ProcessID);
            }
            found = Process32NextW(snapshot.0, &mut entry);
        }
        Some(pids)
    }
}

fn command_line(pid: u32) -> Option<String> {
    // Eight bytes at a time: the header at the start of the buffer holds a pointer.
    let mut held = vec![0u64; LINE_BYTES.div_ceil(size_of::<u64>())];
    // SAFETY: the call writes at most the size it is given, and on success a header whose text lies in the same buffer.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let process = Handle(process);
        let size = (held.len() * size_of::<u64>()) as u32;
        let status = NtQueryInformationProcess(process.0, ProcessCommandLineInformation, held.as_mut_ptr().cast(), size, std::ptr::null_mut());
        if status < 0 {
            return None;
        }
        let text = &*held.as_ptr().cast::<UNICODE_STRING>();
        if text.Buffer.is_null() {
            return None;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(text.Buffer, usize::from(text.Length) / size_of::<u16>())))
    }
}

/// Whether the process `pid` runs and its command line has the word `argument`: its number may be another program's by now.
pub fn runs_with(pid: u32, argument: &str) -> bool {
    command_line(pid).is_some_and(|line| line.split_whitespace().any(|word| word == argument))
}

/// One entry per running `name`, `None` for a line that cannot be read; `None` when the processes cannot be listed.
pub fn command_lines_of(name: &str) -> Option<Vec<Option<String>>> {
    Some(pids_of(name)?.into_iter().map(command_line).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_program_is_found_with_its_command_line() {
        let own = std::env::current_exe().unwrap();
        let name = own.file_name().unwrap().to_string_lossy().to_uppercase();
        let lines = command_lines_of(&name).unwrap();
        assert!(lines.iter().flatten().any(|line| line.to_uppercase().contains(name.trim_end_matches(".EXE"))), "{lines:?}");
        assert_eq!(command_lines_of("no such program.exe"), Some(Vec::new()));
    }
}

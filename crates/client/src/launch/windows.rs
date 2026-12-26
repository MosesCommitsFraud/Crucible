//! Starts a program that has nothing to do with this one any more. What Rust offers always hands on every handle that may
//! be handed on. After a few shells there are some that nobody here knows, and the daemon would hold them open: `ssh`
//! waits for the end of what it reads as long as the daemon runs.
#![expect(unsafe_code, reason = "Windows offers this only as a C function")]

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::process::Command;
use std::ptr::null;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED};
use windows_sys::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    DETACHED_PROCESS, PROCESS_INFORMATION, STARTUPINFOW,
};

/// Only the program and its variables count, not its arguments or where its output goes: it has no output.
pub fn detached(command: &mut Command) -> io::Result<()> {
    let own = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_UNICODE_ENVIRONMENT;
    let variables = block(std::env::vars_os(), command.get_envs());
    // The SSH server ends all that a connection started together with it, unless it leaves that group.
    match create(command.get_program(), &variables, own | CREATE_BREAKAWAY_FROM_JOB) {
        // Not every group lets go.
        Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
            create(command.get_program(), &variables, own)
        }
        started => started,
    }
}

fn create(program: &OsStr, variables: &[u16], flags: u32) -> io::Result<()> {
    let name: Vec<u16> = program.encode_wide().chain([0]).collect();
    let quote = u16::from(b'"');
    let mut line: Vec<u16> = [quote].into_iter().chain(program.encode_wide()).chain([quote, 0]).collect();
    let how = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut started = PROCESS_INFORMATION::default();
    // SAFETY: every pointer is null where that is allowed, or leads to something that lives until the call is over. Name,
    // line and variables end with the zeros they need, and the line may be changed.
    let done = unsafe {
        CreateProcessW(
            name.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            flags,
            variables.as_ptr().cast(),
            null(),
            &raw const how,
            &raw mut started,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    for handle in [started.hThread, started.hProcess] {
        // SAFETY: both were just opened and belong to this function alone.
        unsafe { CloseHandle(handle) };
    }
    Ok(())
}

/// The variables as Windows takes them: `NAME=value` in the order of their names, each with a zero, and one more.
fn block<'a>(
    own: impl Iterator<Item = (OsString, OsString)>,
    changes: impl Iterator<Item = (&'a OsStr, Option<&'a OsStr>)>,
) -> Vec<u16> {
    // Names that differ only in case are the same.
    let mut all: BTreeMap<OsString, (OsString, OsString)> =
        own.map(|(name, value)| (name.to_ascii_uppercase(), (name, value))).collect();
    for (name, value) in changes {
        match value {
            Some(value) => all.insert(name.to_ascii_uppercase(), (name.into(), value.into())),
            None => all.remove(&name.to_ascii_uppercase()),
        };
    }
    let mut block = Vec::new();
    for (name, value) in all.values() {
        block.extend(name.encode_wide().chain([u16::from(b'=')]).chain(value.encode_wide()).chain([0]));
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_are_changed_whatever_their_case() {
        let own = [("Path", "a"), ("APPDIR", "b"), ("=C:", r"C:\x")]
            .map(|(name, value)| (name.into(), value.into()));
        let changes = [("PATH", Some("ü")), ("appdir", None), ("Z", Some(""))];
        let changes = changes.map(|(name, value)| (OsStr::new(name), value.map(OsStr::new)));
        let block = block(own.into_iter(), changes.into_iter());
        assert_eq!(String::from_utf16(&block).unwrap(), "=C:=C:\\x\0PATH=ü\0Z=\0\0");
        assert_eq!(super::block([].into_iter(), [].into_iter()), [0, 0]);
    }

    #[test]
    fn a_program_that_is_missing_is_an_error() {
        let error = detached(&mut Command::new(r"C:\crucible\no such program.exe")).unwrap_err();
        assert!(matches!(error.kind(), io::ErrorKind::NotFound), "{error}");
    }
}

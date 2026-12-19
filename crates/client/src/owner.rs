//! Whose a named pipe is. Another user of the computer could take the daemon's name before it does.

#![expect(unsafe_code, reason = "Windows offers this only as C functions")]

use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::{io, ptr};

use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Something that Windows allocated for the caller.
struct Local(*mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: it came from a function whose result is freed this way, and nobody else frees it.
        unsafe { LocalFree(self.0) };
    }
}

fn done(result: i32) -> io::Result<()> {
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// The user this process runs as, as Windows writes it: `S-1-5-21-…`.
fn user() -> io::Result<String> {
    let mut token = ptr::null_mut();
    // SAFETY: the handle of this process is always valid, and `token` outlives the call.
    done(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) })?;
    // SAFETY: the call succeeded, so this is an open handle that nobody else closes.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    // More than the longest identifier needs, aligned for the pointer at its start.
    let mut found = [0_u64; 32];
    let mut length = 0;
    // SAFETY: `found` is as long as it says, and the call writes no more than that.
    done(unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            found.as_mut_ptr().cast(),
            size_of_val(&found) as u32,
            &mut length,
        )
    })?;
    // SAFETY: the call succeeded, so `found` starts with this and the identifier is behind it.
    written(unsafe { (*found.as_ptr().cast::<TOKEN_USER>()).User.Sid })
}

/// `identifier` has to point to a valid one.
fn written(identifier: PSID) -> io::Result<String> {
    let mut text = ptr::null_mut();
    // SAFETY: both callers pass an identifier that Windows gave them and that still exists.
    done(unsafe { ConvertSidToStringSidW(identifier, &mut text) })?;
    let _free = Local(text.cast());
    // SAFETY: the call succeeded, so the text ends with a zero.
    let length = (0..).take_while(|at| unsafe { *text.add(*at) } != 0).count();
    // SAFETY: these were just counted.
    Ok(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) }))
}

fn owner(of: &impl AsRawHandle) -> io::Result<String> {
    let (mut identifier, mut descriptor) = (ptr::null_mut(), ptr::null_mut());
    // SAFETY: the handle is open as long as `of` is borrowed. What is not asked for may be null.
    let error = unsafe {
        GetSecurityInfo(
            of.as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut identifier,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut descriptor,
        )
    };
    if error != 0 {
        return Err(io::Error::from_raw_os_error(error as i32));
    }
    // The identifier is inside of it.
    let _free = Local(descriptor);
    written(identifier)
}

/// Fails if the other end belongs to someone else. Nobody can give away a pipe in the name of another user.
pub fn check(pipe: &impl AsRawHandle) -> io::Result<()> {
    if owner(pipe)? == user()? {
        return Ok(());
    }
    Err(io::Error::new(io::ErrorKind::PermissionDenied, "another user of this computer offers this pipe"))
}

/// A pipe that belongs to this user, also if the process runs as administrator, and that only they can open.
pub fn create(options: &ServerOptions, endpoint: &OsStr) -> io::Result<NamedPipeServer> {
    let user = user()?;
    let rights =
        OsStr::new(&format!("O:{user}D:P(A;;GA;;;{user})")).encode_wide().chain([0]).collect::<Vec<_>>();
    let mut descriptor = ptr::null_mut();
    // SAFETY: `rights` ends with a zero, and `descriptor` outlives the call.
    done(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            rights.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    })?;
    let _free = Local(descriptor);
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    // SAFETY: the attributes and what they point to exist until the pipe does.
    unsafe { options.create_with_security_attributes_raw(endpoint, (&raw mut attributes).cast()) }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[tokio::test]
    async fn a_pipe_belongs_to_the_user_who_offers_it() {
        let endpoint = format!(r"\\.\pipe\crucible-owner-{}", std::process::id());
        let server = create(ServerOptions::new().first_pipe_instance(true), endpoint.as_ref()).unwrap();
        check(&server).unwrap();
        let client = tokio::net::windows::named_pipe::ClientOptions::new().open(&endpoint).unwrap();
        check(&client).unwrap();
    }

    #[test]
    fn what_belongs_to_the_system_is_not_the_users() {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\kernel32.dll");
        let file = std::fs::File::open(system).unwrap();
        assert_eq!(check(&file).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    }
}

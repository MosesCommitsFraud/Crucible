//! What belongs to this user alone: named pipes, because another user of the computer could take the daemon's name
//! before it does, and files with secrets.

#![expect(unsafe_code, reason = "Windows offers this only as C functions")]

use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::{fs, io, ptr};

use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows_sys::Win32::Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL};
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

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// Makes something that belongs to this user, also if the process runs as administrator, and that only they can open.
/// What `make` gets exists as long as it runs.
fn alone<T>(make: impl FnOnce(*mut SECURITY_ATTRIBUTES) -> io::Result<T>) -> io::Result<T> {
    let user = user()?;
    let rights = wide(OsStr::new(&format!("O:{user}D:P(A;;GA;;;{user})")));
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
    make(&raw mut attributes)
}

pub fn create(options: &ServerOptions, endpoint: &OsStr) -> io::Result<NamedPipeServer> {
    // SAFETY: the attributes and what they point to exist until the pipe does.
    alone(|it| unsafe { options.create_with_security_attributes_raw(endpoint, it.cast()) })
}

/// A new file to write to, which nobody else can open.
pub fn file(path: &Path) -> io::Result<fs::File> {
    let path = wide(path.as_os_str());
    alone(|attributes| {
        // SAFETY: the path ends with a zero, and the attributes exist until the file does.
        let file = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_WRITE,
                0,
                attributes,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if file == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call succeeded, so this is an open handle that nobody else closes.
        Ok(unsafe { fs::File::from_raw_handle(file) })
    })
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
    fn a_file_with_secrets_is_for_the_user_alone() {
        let dir = std::env::temp_dir().join(format!("crucible-alone-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("secret");
        io::Write::write_all(&mut file(&path).unwrap(), b"s").unwrap();
        assert!(file(&path).is_err(), "one that is there already is not taken");
        assert_eq!(fs::read(&path).unwrap(), b"s");
        let said = std::process::Command::new("icacls").arg(&path).output().unwrap();
        let said = String::from_utf8_lossy(&said.stdout).into_owned();
        fs::remove_dir_all(&dir).unwrap();
        // Nothing comes from the folder, and there is one entry with everything.
        assert_eq!((said.matches("(F)").count(), said.matches(":(").count()), (1, 1), "{said}");
    }

    #[test]
    fn what_belongs_to_the_system_is_not_the_users() {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\kernel32.dll");
        let file = std::fs::File::open(system).unwrap();
        assert_eq!(check(&file).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    }
}

//! Asks for pages, such as those of Open VSX, with `curl`, which every system has.

use std::io::{ErrorKind, Read};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::Fault;

/// Says that nobody waits for the answer any longer.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Where the answers come from. Tests have their own.
pub trait Web: Send + Sync {
    /// What is at `url`, if it is no larger than `most` bytes and comes within `seconds`.
    fn get(&self, url: &str, most: usize, seconds: u32, stop: &Stop) -> Result<Vec<u8>, Fault>;

    /// How large it is, if that is known.
    fn size(&self, url: &str, seconds: u32, stop: &Stop) -> Result<Option<u64>, Fault>;
}

pub struct Curl;

impl Web for Curl {
    fn get(&self, url: &str, most: usize, seconds: u32, stop: &Stop) -> Result<Vec<u8>, Fault> {
        let most_said = most.to_string();
        run(command(url, seconds, &["--max-filesize", &most_said]), most, stop)
    }

    fn size(&self, url: &str, seconds: u32, stop: &Stop) -> Result<Option<u64>, Fault> {
        let said = run(command(url, seconds, &["--head"]), 64 * 1024, stop)?;
        Ok(length(&String::from_utf8_lossy(&said)))
    }
}

/// Goes nowhere but to encrypted pages, whatever a page leads to.
fn command(url: &str, seconds: u32, more: &[&str]) -> Command {
    let mut command = Command::new("curl");
    command
        .args(["--disable", "--silent", "--fail", "--location", "--max-redirs", "5", "--globoff"])
        .args(["--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "10"])
        .args(["--max-time", &seconds.to_string()])
        .args(more)
        .args(["--url", url]);
    command
}

/// What the last of the answers says about its size. Those before it lead there.
fn length(heads: &str) -> Option<u64> {
    let last = heads.trim_end().rsplit("\r\n\r\n").next()?;
    let mut lines = last.lines().filter_map(|it| it.split_once(':'));
    let said = lines.find(|(name, _)| name.eq_ignore_ascii_case("content-length"))?.1;
    said.trim().parse().ok()
}

/// What a program writes, up to `most` bytes. It ends with the wait for it.
pub fn run(mut command: Command, most: usize, stop: &Stop) -> Result<Vec<u8>, Fault> {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    if stop.is_set() {
        return Err(Fault::Unavailable);
    }
    let name = command.get_program().to_string_lossy().into_owned();
    let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let mut child = child.map_err(|error| match error.kind() {
        ErrorKind::NotFound => Fault::Program(name),
        _ => Fault::Unavailable,
    })?;
    let (mut said, mut part) = (Vec::new(), [0; 1 << 14]);
    let out = child.stdout.as_mut().ok_or(Fault::Unavailable)?;
    let read = loop {
        match out.read(&mut part) {
            _ if stop.is_set() => break Err(Fault::Unavailable),
            Ok(0) => break Ok(()),
            Ok(count) => said.extend_from_slice(&part[..count]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => break Err(Fault::Unavailable),
        }
        if said.len() > most {
            break Err(Fault::TooLarge);
        }
    };
    if read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| Fault::Unavailable)?;
    read?;
    match status.code() {
        Some(0) => Ok(said),
        // These are the numbers of `curl`; what unpacks an archive has just one or two.
        Some(28) => Err(Fault::Slow),
        Some(63) => Err(Fault::TooLarge),
        _ => Err(Fault::Unavailable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_is_that_of_the_page_it_leads_to() {
        let heads = "HTTP/2 302\r\ncontent-length: 5\r\nlocation: x\r\n\r\nHTTP/2 200\r\nContent-Length: 7000\r\n\r\n";
        assert_eq!(length(heads), Some(7000));
        assert_eq!(length("HTTP/2 302\r\ncontent-length: 5\r\n\r\nHTTP/2 200\r\ndate: x\r\n\r\n"), None);
    }

    #[test]
    fn only_encrypted_pages_are_asked_for() {
        let command = command("https://open-vsx.org/a", 9, &["--head"]);
        let said: Vec<_> = command.get_args().map(|it| it.to_string_lossy().into_owned()).collect();
        assert!(said.windows(2).any(|it| it == ["--proto-redir", "=https"]));
        assert_eq!(said[said.len() - 2..], ["--url", "https://open-vsx.org/a"]);
    }

    #[test]
    fn a_program_that_is_missing_is_named() {
        let missing = Command::new("crucible-has-no-such-program");
        let fault = run(missing, 1, &Stop::default());
        assert_eq!(fault, Err(Fault::Program("crucible-has-no-such-program".into())));
    }
}

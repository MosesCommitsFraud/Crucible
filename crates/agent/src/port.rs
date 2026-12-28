//! Ports that a folder has to itself, so that the servers of several worktrees can run at the same time.
//!
//! They follow from where the folder is. So they stay the same without being kept anywhere, and two folders share them
//! only by a rare chance.

use std::path::Path;

/// Holds the first of them, for everything that Crucible starts in the folder.
pub const PORT: &str = "CRUCIBLE_PORT";
/// How many each folder has.
pub const COUNT: u16 = 10;

/// Below those that systems hand out by themselves.
const FIRST: u16 = 20_000;
const FOLDERS: u32 = 1276;
/// Minecraft, MongoDB with Steam, and Plex listen in these.
const TAKEN: [u16; 3] = [25_560, 27_010, 32_400];

/// The first port of a folder.
pub fn of(folder: &Path) -> u16 {
    let path = folder.to_string_lossy().replace('\\', "/");
    let path = path.trim_end_matches('/');
    let path = if cfg!(windows) { path.to_ascii_lowercase() } else { path.to_owned() };
    // FNV-1a, which the daemon in Blood does the same way.
    let hash =
        path.bytes().fold(0x811c_9dc5_u32, |hash, it| (hash ^ u32::from(it)).wrapping_mul(0x0100_0193));
    let port = FIRST + (hash % FOLDERS) as u16 * COUNT;
    if TAKEN.contains(&port) { port + COUNT } else { port }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_keeps_its_ports_and_others_have_their_own() {
        let one = of(Path::new("/work/trees/one"));
        assert_eq!(one, of(Path::new("/work/trees/one/")));
        // The daemon in Blood has the same numbers in its test.
        assert_eq!([one, of(Path::new("/work/trees/two"))], [25700, 27560]);
        for at in 0..5000 {
            let port = of(Path::new(&format!("/trees/{at}")));
            assert!(
                (FIRST..32_760).contains(&port) && port.is_multiple_of(COUNT) && !TAKEN.contains(&port),
                "{port}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn how_a_path_is_written_makes_no_difference() {
        assert_eq!(of(Path::new(r"C:\Trees\One")), of(Path::new("c:/trees/one")));
    }
}

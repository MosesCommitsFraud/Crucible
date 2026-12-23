//! What the setup brings, and bringing it onto this computer. Rune does the work, in a second run of this same program
//! without a window, exactly as an update from within Crucible does it. This only starts that and watches how far it is.

use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use rune_update::win_install::{self, InstallLocation, OverlayInfo, ProductSpec, folders, registry};

use super::work::{Plan, Runs, Say, Step};

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

/// What Crucible is without what the package says about itself.
pub fn product() -> ProductSpec {
    let programs = ["crucible.exe", "crucibled.exe"].map(str::to_owned);
    ProductSpec::new(
        "Crucible",
        "io.github.mosescommitsfraud.crucible",
        "crucible-desktop.exe",
        env!("CARGO_PKG_VERSION"),
    )
    .with_scheme("")
    .with_homepage(env!("CARGO_PKG_REPOSITORY"))
    .with_allowed_existing_exes(programs.to_vec())
    .with_protected_data_dirs(data().into_iter().collect())
}

/// Where the threads are. Nothing is installed there.
pub fn data() -> Option<PathBuf> {
    let named = std::env::var_os("CRUCIBLE_DATA").filter(|it| !it.is_empty()).map(PathBuf::from);
    named.or_else(|| Some(folders::local_app_data()?.join("Crucible")))
}

#[derive(Clone)]
pub struct Package {
    setup: PathBuf,
    spec: ProductSpec,
    /// How large everything in it is once it is unpacked.
    unpacked: u64,
}

impl Package {
    /// The one that this program carries, if it does.
    pub fn of_this() -> Result<Option<Self>, String> {
        let setup = std::env::current_exe().map_err(|error| error.to_string())?;
        let Some(info) = win_install::read_overlay_from_path(&setup)? else { return Ok(None) };
        let unpacked = unpacked(&setup, &info).unwrap_or_default();
        Ok(Some(Self { setup, spec: info.meta.merge_onto(&product()), unpacked }))
    }

    pub fn version(&self) -> &str {
        &self.spec.version
    }

    /// Where it is installed already.
    pub fn installed(&self) -> Option<PathBuf> {
        win_install::installed_root(&self.spec).filter(|it| it.join(&self.spec.exe).is_file())
    }

    pub fn plan(&self) -> Plan {
        if self.installed().is_none() {
            return Plan::New;
        }
        match registry::read_display_version_under(win_install::UNINSTALL_KEY, &self.spec.app_id) {
            Some(there) if there == self.spec.version => Plan::Again,
            Some(there) if win_install::is_superseded_version(&self.spec.version, &there) => {
                Plan::Back(there)
            }
            there => Plan::Update(there),
        }
    }

    pub fn usual_folder(&self) -> PathBuf {
        win_install::default_root(&self.spec).unwrap_or_default()
    }

    /// The folder for one that was picked. It is one of its own, since an update replaces all of it.
    pub fn folder_in(&self, picked: &Path) -> PathBuf {
        let named = picked.file_name().is_some_and(|it| it.eq_ignore_ascii_case(&self.spec.folder));
        if named && self.takes(picked) { picked.to_owned() } else { picked.join(&self.spec.folder) }
    }

    fn takes(&self, folder: &Path) -> bool {
        InstallLocation::resolve(&self.spec, Some(folder)).is_ok()
    }

    /// Usually the daemon runs from a copy elsewhere, but not if someone started it by hand.
    pub fn runs_in(&self, folder: &Path) -> Runs {
        if !win_install::running_exe(&folder.join("crucibled.exe")).is_empty() {
            Runs::Agents
        } else if InstallLocation::resolve(&self.spec, Some(folder)).is_ok_and(|it| it.running()) {
            Runs::Window
        } else {
            Runs::Nothing
        }
    }

    pub fn is_on_desktop(&self) -> bool {
        let link = self.spec.shortcut_file_name().ok().zip(folders::desktop());
        link.is_some_and(|(name, desktop)| desktop.join(name).is_file())
    }

    pub fn install(&self, folder: &Path, desktop: bool, say: &Say) -> Result<(), String> {
        let mut command = Command::new(&self.setup);
        command.arg("--root").arg(folder).arg("--no-launch");
        if desktop {
            command.arg("--desktop-shortcut");
        }
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|error| error.to_string())?;
        let mut unpacking = false;
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
                break status;
            }
            let there = unpacked_in(folder, child.id());
            unpacking |= there.is_some();
            match there {
                Some(bytes) if bytes < self.unpacked => {
                    say(Step::Unpacking(bytes as f32 / self.unpacked as f32));
                }
                None if !unpacking => say(Step::Checking),
                _ => say(Step::Placing),
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        if status.success() {
            return Ok(());
        }
        let mut said = Vec::new();
        if let Some(mut errors) = child.stderr.take() {
            let _ = errors.read_to_end(&mut said);
        }
        let said = String::from_utf8_lossy(&said);
        let said = said.trim().trim_start_matches("error: ");
        Err(if said.is_empty() { status.to_string() } else { said.to_owned() })
    }

    /// Starts what was installed. It outlives this program.
    pub fn open(&self, folder: &Path) -> Result<(), String> {
        let from = folders::profile().unwrap_or_else(std::env::temp_dir);
        let mut command = Command::new(folder.join(&self.spec.exe));
        command.current_dir(from).creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command.spawn().map(drop).map_err(|error| error.to_string())
    }
}

/// Before it is in its place, everything lies in a folder beside that, which is named after the process.
fn unpacked_in(folder: &Path, process: u32) -> Option<u64> {
    let name = format!(".{}.install-staging-{process}-", folder.file_name()?.to_string_lossy());
    let entries = std::fs::read_dir(folder.parent()?).ok()?;
    let mut beside = entries.flatten().filter(|it| it.file_name().to_string_lossy().starts_with(&name));
    beside.next().map(|it| size(&it.path()))
}

fn size(folder: &Path) -> u64 {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let sizes = entries.map(|it| match it.metadata() {
        Ok(about) if about.is_dir() => size(&it.path()),
        Ok(about) => about.len(),
        Err(_) => 0,
    });
    sizes.sum()
}

fn unpacked(setup: &Path, info: &OverlayInfo) -> Option<u64> {
    let mut file = std::fs::File::open(setup).ok()?;
    file.seek(SeekFrom::Start(info.footer.payload_offset)).ok()?;
    let mut archive = Vec::new();
    file.take(info.footer.payload_len).read_to_end(&mut archive).ok()?;
    listed(&archive)
}

/// What the list at the end of a ZIP says about the sizes of its files.
fn listed(archive: &[u8]) -> Option<u64> {
    let number = |at: usize, long: usize| -> Option<usize> {
        let bytes = archive.get(at..at + long)?;
        Some(bytes.iter().rev().fold(0, |sum, byte| sum << 8 | usize::from(*byte)))
    };
    let end = archive.windows(4).rposition(|it| it == b"PK\x05\x06")?;
    let (files, mut at) = (number(end + 10, 2)?, number(end + 16, 4)?);
    let mut sum = 0;
    for _ in 0..files {
        archive.get(at..)?.starts_with(b"PK\x01\x02").then_some(())?;
        sum += number(at + 24, 4)?;
        at += 46 + number(at + 28, 2)? + number(at + 30, 2)? + number(at + 32, 2)?;
    }
    u64::try_from(sum).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zip_says_how_large_its_files_are() {
        let entry = |size: u32, name: &str| {
            let mut it = b"PK\x01\x02".to_vec();
            it.resize(46, 0);
            it[24..28].copy_from_slice(&size.to_le_bytes());
            it[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
            it.extend(name.bytes());
            it
        };
        let mut archive = b"what was packed".to_vec();
        let list = archive.len() as u32;
        archive.extend(entry(70_000, "crucible-desktop.exe"));
        archive.extend(entry(12, "LICENSE"));
        let mut end = b"PK\x05\x06".to_vec();
        end.resize(22, 0);
        end[10] = 2;
        end[16..20].copy_from_slice(&list.to_le_bytes());
        archive.extend(end);
        assert_eq!(listed(&archive), Some(70_012));
        assert_eq!(listed(b"no archive"), None);
    }

    #[test]
    fn it_never_goes_right_into_a_folder_with_something_else() {
        let root = std::env::temp_dir().join(format!("crucible-setup-{}", std::process::id()));
        let own = root.join("crucible");
        std::fs::create_dir_all(&own).unwrap();
        let mut spec = product();
        spec.app_id += ".test";
        let package = Package { setup: PathBuf::new(), spec, unpacked: 0 };
        assert_eq!(package.folder_in(&root), root.join("Crucible"));
        assert_eq!(package.folder_in(&own), own, "an empty one of that name");
        std::fs::write(own.join("notes.txt"), "").unwrap();
        assert_eq!(package.folder_in(&own), own.join("Crucible"), "one of someone else");
        std::fs::write(own.join("crucible-desktop.exe"), "").unwrap();
        assert_eq!(package.folder_in(&own), own, "one that has it already");
        std::fs::remove_dir_all(&root).unwrap();
    }
}

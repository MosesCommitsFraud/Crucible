//! What the computer runs on and whether somebody is there, as far as the work nobody asked for depends on it.

use crucible_proto::Chores;

/// What is not known counts as no.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power {
    pub battery: bool,
    pub saves: bool,
    pub locked: bool,
}

impl Power {
    /// Whether the work has to wait until this is otherwise.
    pub fn holds(self, chores: &Chores) -> bool {
        chores.battery && self.battery || chores.saving && self.saves || chores.locked && self.locked
    }
}

/// Whether the work waits. The system is only asked for what matters.
pub async fn holds(chores: Chores) -> bool {
    let cares = chores.battery || chores.saving || chores.locked;
    cares && tokio::task::spawn_blocking(system::now).await.is_ok_and(|it| it.holds(&chores))
}

#[cfg(windows)]
mod system {
    #![expect(unsafe_code, reason = "Windows offers this only as C functions")]

    use std::ptr;

    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSActive, WTSFreeMemory,
        WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
    };

    use super::Power;

    pub fn now() -> Power {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is what the call fills, and it outlives the call.
        let known = unsafe { GetSystemPowerStatus(&mut status) } != 0;
        Power {
            battery: known && status.ACLineStatus == 0,
            saves: known && status.SystemStatusFlag == 1,
            locked: locked(),
        }
    }

    fn locked() -> bool {
        let mut found = ptr::null_mut();
        let mut length = 0;
        // SAFETY: both places outlive the call, and what it allocates is freed below.
        let done = unsafe {
            WTSQuerySessionInformationW(
                WTS_CURRENT_SERVER_HANDLE,
                WTS_CURRENT_SESSION,
                WTSSessionInfoEx,
                &mut found,
                &mut length,
            )
        };
        if done == 0 || found.is_null() {
            return false;
        }
        let whole = length as usize >= size_of::<WTSINFOEXW>();
        let locked = whole && {
            // SAFETY: the call gave at least this much, and says with `Level` that the first form is meant. It need
            // not lie where the type wants it.
            let info = unsafe { ptr::read_unaligned(found.cast::<WTSINFOEXW>()) };
            // SAFETY: as above, it is the only form there is.
            let seat = unsafe { info.Data.WTSInfoExLevel1 };
            // One without a screen, like that of a service, is never locked.
            info.Level == 1
                && seat.SessionState == WTSActive
                && seat.SessionFlags == WTS_SESSIONSTATE_LOCK as i32
        };
        // SAFETY: it came from the call above, and nothing points into it any more.
        unsafe { WTSFreeMemory(found.cast()) };
        locked
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::Power;

    pub fn now() -> Power {
        let (battery, saves) =
            super::pmset(&super::said("pmset", &["-g", "batt"]), &super::said("pmset", &["-g"]));
        let screen = super::said("ioreg", &["-n", "Root", "-d1", "-a"]);
        Power { battery, saves, locked: super::screen_locked(&screen) }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use std::fs;
    use std::path::Path;

    use super::Power;

    pub fn now() -> Power {
        let profile = fs::read_to_string("/sys/firmware/acpi/platform_profile").unwrap_or_default();
        let seat = super::said("loginctl", &["show-session", "auto", "--property=LockedHint", "--value"]);
        Power {
            battery: super::unplugged(Path::new("/sys/class/power_supply")),
            saves: profile.trim() == "low-power",
            locked: seat.trim() == "yes",
        }
    }
}

/// What a program of the system says, or nothing where it is missing.
#[cfg(not(windows))]
fn said(program: &str, args: &[&str]) -> String {
    let mut command = std::process::Command::new(program);
    let output = command.args(args).stdin(std::process::Stdio::null()).output();
    output.map(|it| String::from_utf8_lossy(&it.stdout).into_owned()).unwrap_or_default()
}

/// Whether there is a plug, and none of them has power.
#[cfg(any(test, not(any(windows, target_os = "macos"))))]
fn unplugged(folder: &std::path::Path) -> bool {
    let read =
        |folder: &std::path::Path, name| std::fs::read_to_string(folder.join(name)).unwrap_or_default();
    let supplies = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|it| it.path());
    let mut plugs = supplies.filter(|it| matches!(read(it, "type").trim(), "Mains" | "USB")).peekable();
    plugs.peek().is_some() && plugs.all(|it| read(&it, "online").trim() == "0")
}

/// Whether it runs on its battery and whether it saves power, from the two answers of `pmset`.
#[cfg(any(test, target_os = "macos"))]
fn pmset(source: &str, settings: &str) -> (bool, bool) {
    let saves = settings.lines().any(|it| {
        let mut words = it.split_whitespace();
        words.next() == Some("lowpowermode") && words.next() == Some("1")
    });
    (source.contains("'Battery Power'"), saves)
}

#[cfg(any(test, target_os = "macos"))]
fn screen_locked(said: &str) -> bool {
    let after = said.split_once("<key>CGSSessionScreenIsLocked</key>");
    after.is_some_and(|it| it.1.trim_start().starts_with("<true/>"))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crucible_proto::ChoresWay;

    use super::*;

    #[test]
    fn work_waits_only_for_what_the_user_wants_it_to() {
        let [battery, saves, locked] = [
            Power { battery: true, ..Power::default() },
            Power { saves: true, ..Power::default() },
            Power { locked: true, ..Power::default() },
        ];
        let held = |way: ChoresWay| [battery, saves, locked].map(|it| it.holds(&way.chores()));
        assert_eq!(held(ChoresWay::Performance), [false, false, true]);
        assert_eq!(held(ChoresWay::Balanced), [false, true, true]);
        assert_eq!(held(ChoresWay::Saver), [true, true, true]);
        assert!(!Power::default().holds(&ChoresWay::Saver.chores()));
    }

    #[test]
    fn a_computer_runs_on_its_battery_once_no_plug_has_power() {
        let folder = tempfile::tempdir().unwrap();
        let supply = |name: &str, kind: &str, online: &str| {
            let it = folder.path().join(name);
            fs::create_dir_all(&it).unwrap();
            fs::write(it.join("type"), format!("{kind}\n")).unwrap();
            fs::write(it.join("online"), format!("{online}\n")).unwrap();
        };
        assert!(!unplugged(folder.path()), "nothing is known");
        supply("BAT0", "Battery", "0");
        assert!(!unplugged(folder.path()), "a mouse may have one too");
        supply("AC", "Mains", "0");
        assert!(unplugged(folder.path()));
        supply("usb", "USB", "1");
        assert!(!unplugged(folder.path()));
    }

    #[test]
    fn the_answers_of_macos_are_understood() {
        let settings = "System-wide power settings:\nCurrently in use:\n lowpowermode         1\n sleep 1\n";
        assert_eq!(pmset("Now drawing from 'Battery Power'\n", settings), (true, true));
        assert_eq!(pmset("Now drawing from 'AC Power'\n", " lowpowermode 0\n"), (false, false));
        assert!(screen_locked("<key>CGSSessionScreenIsLocked</key>\n\t\t<true/>"));
        assert!(!screen_locked("<key>IOConsoleUsers</key>"));
    }

    #[tokio::test]
    async fn the_system_can_be_asked() {
        let nothing = Chores { battery: false, saving: false, locked: false, ..Chores::default() };
        assert!(!holds(nothing).await);
        let _ = system::now();
    }
}

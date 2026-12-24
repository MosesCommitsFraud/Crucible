//! What the setup says, in the language of the system.

pub struct Texts {
    pub about: &'static str,
    pub install: &'static str,
    pub kept: &'static str,
    pub update: &'static str,
    pub update_to: &'static str,
    pub update_from: &'static str,
    pub again: &'static str,
    pub again_title: &'static str,
    pub same: &'static str,
    pub older_title: &'static str,
    pub older: &'static str,
    pub older_button: &'static str,
    pub running: &'static str,
    pub stops: &'static str,
    pub folder: &'static str,
    pub change: &'static str,
    pub choose: &'static str,
    pub desktop: &'static str,
    pub checking: &'static str,
    pub unpacking: &'static str,
    pub placing: &'static str,
    pub ready: &'static str,
    pub found_in: &'static str,
    pub open: &'static str,
    pub close: &'static str,
    pub failed: &'static str,
    pub failed_why: &'static str,
    pub not_opened: &'static str,
    pub broken: &'static str,
    pub back: &'static str,
    pub minimize: &'static str,
    pub percent: &'static str,
}

static GERMAN: Texts = Texts {
    about: "Gieß deine Ideen\nin Software.",
    install: "Installieren",
    kept: "Deine Threads und Einstellungen bleiben erhalten.",
    update: "Aktualisieren",
    update_to: "Update auf {}",
    update_from: "Installiert ist {}.",
    again: "Neu installieren",
    again_title: "Schon installiert",
    same: "Version {} ist bereits auf diesem Rechner.",
    older_title: "Neuere Version gefunden",
    older: "Installiert ist {}, dieses Setup bringt {}. Die ältere Version kann deine Threads vielleicht nicht mehr öffnen.",
    older_button: "Trotzdem installieren",
    running: "Crucible ist geöffnet und wird dafür geschlossen. Deine Agenten arbeiten im Hintergrund weiter.",
    stops: "Crucible wird dafür geschlossen. Agenten, die gerade arbeiten, werden dabei angehalten.",
    folder: "Ordner",
    change: "Ändern",
    choose: "Ordner für Crucible wählen",
    desktop: "Verknüpfung auf dem Desktop",
    checking: "Der Tiegel wird heiß",
    unpacking: "Das Metall fließt",
    placing: "Crucible nimmt Form an",
    ready: "Fertig gegossen",
    found_in: "Crucible ist bereit. Du findest es auch im Startmenü.",
    open: "Crucible öffnen",
    close: "Schließen",
    failed: "Das hat nicht geklappt",
    failed_why: "Crucible wurde nicht installiert. Meldung:",
    not_opened: "Crucible ist installiert, ließ sich aber nicht öffnen. Meldung:",
    broken: "Diese Datei ist unvollständig. Bitte lade das Setup noch einmal herunter.",
    back: "Zurück",
    minimize: "Minimieren",
    percent: "{} %",
};

static ENGLISH: Texts = Texts {
    about: "Cast your ideas\ninto software.",
    install: "Install",
    kept: "Your threads and settings are kept.",
    update: "Update",
    update_to: "Update to {}",
    update_from: "Version {} is installed.",
    again: "Reinstall",
    again_title: "Already installed",
    same: "Version {} is on this computer already.",
    older_title: "Newer version found",
    older: "Version {} is installed, and this setup brings {}. The older version may not be able to open your threads.",
    older_button: "Install anyway",
    running: "Crucible is open and will be closed for this. Your agents go on in the background.",
    stops: "Crucible will be closed for this. Agents that are at work are stopped.",
    folder: "Folder",
    change: "Change",
    choose: "Choose a folder for Crucible",
    desktop: "Desktop shortcut",
    checking: "The crucible heats up",
    unpacking: "The metal flows",
    placing: "Crucible takes shape",
    ready: "Fresh from the mould",
    found_in: "Crucible is ready. You also find it in the Start menu.",
    open: "Open Crucible",
    close: "Close",
    failed: "That did not work",
    failed_why: "Crucible was not installed. Message:",
    not_opened: "Crucible is installed but could not be opened. Message:",
    broken: "This file is incomplete. Please download the setup again.",
    back: "Back",
    minimize: "Minimize",
    percent: "{}%",
};

/// The texts for a language as the system names it, such as `de-AT`.
pub fn of(language: Option<&str>) -> &'static Texts {
    let german = language
        .is_some_and(|it| it.split(['-', '_']).next().is_some_and(|it| it.eq_ignore_ascii_case("de")));
    if german { &GERMAN } else { &ENGLISH }
}

/// Puts `values` where the braces are.
pub fn fill(text: &str, values: &[&str]) -> String {
    values.iter().fold(text.to_owned(), |text, value| text.replacen("{}", value, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_of_the_system_decides() {
        for language in ["de", "de-AT", "DE_de"] {
            assert_eq!(of(Some(language)).install, "Installieren", "{language}");
        }
        for language in [None, Some("en-US"), Some("den"), Some("")] {
            assert_eq!(of(language).install, "Install", "{language:?}");
        }
        assert_eq!(fill("{} and {}", &["one", "two"]), "one and two");
    }
}

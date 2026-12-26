//! How the card with the details of a thread looks, and the programs it opens the folder in.

use std::path::Path;
use std::process::Command;

use rune::Tx;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::files::EditorKind;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Width {
    #[default]
    Narrow,
    Medium,
    Wide,
}

/// How much it shows of each thing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extent {
    /// What there is height for.
    #[default]
    Fitting,
    /// Everything. What does not fit is scrolled.
    Full,
    Compact,
}

/// Names that this version does not know leave everything as usual.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Face {
    pub width: Width,
    pub extent: Extent,
    /// Without a ground and an edge of its own.
    pub bare: bool,
    /// Nothing is drawn between its sections.
    pub unruled: bool,
    /// Each program is a sign of its own, and none waits in a menu.
    pub signs: bool,
}

impl Face {
    pub const WIDTHS: [Width; 3] = [Width::Narrow, Width::Medium, Width::Wide];
    pub const EXTENTS: [Extent; 3] = [Extent::Fitting, Extent::Full, Extent::Compact];

    pub fn wide(&self) -> f32 {
        match self.width {
            Width::Narrow => crucible_theme::size::INFO,
            Width::Medium => 328.0,
            Width::Wide => 384.0,
        }
    }
}

/// One that the user added. Its command runs in the folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Own {
    pub name: String,
    pub command: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Programs {
    /// Installed, but not wanted here.
    pub hidden: Vec<EditorKind>,
    pub own: Vec<Own>,
    /// The name of the own one that was taken last, if it was one.
    pub last: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Program {
    Known(EditorKind),
    Own(Own),
}

impl App {
    /// All that the folder is offered to. That of the system stays when nothing else is left.
    pub fn programs(&self) -> Vec<Program> {
        let hidden = &self.details.programs.hidden;
        let known = self.editors.iter().map(|it| it.kind).chain([EditorKind::Folder]);
        let known = known.filter(|it| !hidden.contains(it)).map(Program::Known);
        let mut all: Vec<_> =
            known.chain(self.details.programs.own.iter().cloned().map(Program::Own)).collect();
        if all.is_empty() {
            all.push(Program::Known(EditorKind::Folder));
        }
        all
    }

    /// The one that was taken last, as long as it is offered.
    pub fn usual_program(&self) -> Program {
        let all = self.programs();
        let last = self.details.programs.last.as_ref();
        let own =
            last.and_then(|last| all.iter().find(|it| matches!(it, Program::Own(it) if it.name == *last)));
        let known = || all.iter().find(|it| **it == Program::Known(self.opens_in()));
        own.or_else(known).unwrap_or(&all[0]).clone()
    }

    pub fn take_program(&mut self, program: &Program) {
        match program {
            Program::Known(kind) => {
                (self.settings.editor, self.details.programs.last) = (Some(*kind), None);
            }
            Program::Own(own) => self.details.programs.last = Some(own.name.clone()),
        }
    }

    pub fn open_folder(&mut self, tx: &mut Tx) {
        let program = self.usual_program();
        self.open_folder_in(&program, tx);
    }

    pub fn open_folder_in(&mut self, program: &Program, tx: &mut Tx) {
        let Some(folder) = self.own_folder() else { return };
        match program {
            Program::Known(kind) => {
                let opened = match self.editors.iter().find(|it| it.kind == *kind) {
                    Some(it) => tx.open_paths_with(&it.path, [folder]),
                    None => tx.open_path(folder),
                };
                if let Err(error) = opened {
                    self.problem = Some(crate::reason::own(&error.to_string()));
                }
            }
            Program::Own(own) => {
                if let Err(error) = run(&own.command, &folder) {
                    self.problem = Some(crate::reason::own(&error));
                }
            }
        }
    }

    pub fn show_program(&mut self, kind: EditorKind, on: bool) {
        let hidden = &mut self.details.programs.hidden;
        hidden.retain(|it| *it != kind);
        if !on {
            hidden.push(kind);
        }
    }

    /// Another one with this name gives way.
    pub fn add_program(&mut self, name: &str, command: &str) -> bool {
        let (name, command) = (name.trim(), command.trim());
        if name.is_empty() || command.is_empty() {
            return false;
        }
        let own = &mut self.details.programs.own;
        own.retain(|it| it.name != name);
        own.push(Own { name: name.into(), command: command.into() });
        true
    }

    pub fn remove_program(&mut self, name: &str) {
        self.details.programs.own.retain(|it| it.name != name);
        self.details.programs.last.take_if(|it| it == name);
    }
}

/// The shell of the system looks for the program, and nobody waits for it here.
fn run(command: &str, folder: &Path) -> std::io::Result<()> {
    let mut shell;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// Its own window would only flash.
        const NO_WINDOW: u32 = 0x0800_0000;
        shell = Command::new(std::env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into()));
        shell.raw_arg(format!("/D /S /C \"{command}\"")).creation_flags(NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        shell = Command::new("/bin/sh");
        shell.args(["-c", command]);
    }
    let null = std::process::Stdio::null;
    let mut child = shell.current_dir(folder).stdin(null()).stdout(null()).stderr(null()).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_own_program_runs_in_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        run("echo here> \"it is.txt\"", folder.path()).unwrap();
        let there = folder.path().join("it is.txt");
        let start = std::time::Instant::now();
        while !there.exists() {
            assert!(start.elapsed().as_secs() < 20, "nothing ran");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn what_is_kept_can_be_read_again() {
        let face = Face { width: Width::Wide, signs: true, ..Face::default() };
        let kept = serde_json::to_string(&face).unwrap();
        assert_eq!(serde_json::from_str::<Face>(&kept).unwrap(), face);
        assert_eq!(serde_json::from_str::<Face>("{}").unwrap(), Face::default());
    }
}

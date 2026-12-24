//! An installation under way, beside the window.

use super::package::Package;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Checking,
    /// How much of it is there, from 0 to 1.
    Unpacking(f32),
    Placing,
}

impl Step {
    /// Where the metal is by then. Checking takes about as long as unpacking and says nothing about how far it is, so
    /// that `waited` seconds stand for it.
    pub fn share(self, waited: f32) -> f32 {
        match self {
            Self::Checking => 0.35 * (1.0 - (-waited / 1.2).exp()),
            Self::Unpacking(share) => 0.35 + 0.5 * share,
            Self::Placing => 0.9,
        }
    }
}

pub type Say = dyn Fn(Step) + Send;

pub enum News {
    At(Step),
    Ended(Result<(), String>),
}

/// What has to end before anything can be put into the folder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Runs {
    Nothing,
    /// Only the window. The daemon works elsewhere and goes on.
    Window,
    /// The daemon as well, and with it the agents.
    Agents,
}

/// What there is to do on this computer.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    New,
    /// From this version, if it is known.
    Update(Option<String>),
    /// It is there already.
    Again,
    /// The one that is there is newer.
    Back(String),
}

/// Where the package comes from. Only a setup has one; whoever works on the window sees it played.
#[derive(Clone)]
pub enum Source {
    Package(Box<Package>),
    /// This file is not all of a setup.
    Broken,
    Played(Plan),
}

impl Source {
    pub fn version(&self) -> &str {
        match self {
            Self::Package(it) => it.version(),
            Self::Broken | Self::Played(_) => env!("CARGO_PKG_VERSION"),
        }
    }

    pub fn start(&self, folder: PathBuf, desktop: bool) -> Receiver<News> {
        let (say, news) = channel();
        let source = self.clone();
        std::thread::spawn(move || {
            let at = say.clone();
            let said = move |step| drop(at.send(News::At(step)));
            let ended = match source {
                Self::Package(it) => it.install(&folder, desktop, &said),
                Self::Broken | Self::Played(_) => {
                    let _ = (folder, desktop);
                    play(&said);
                    Ok(())
                }
            };
            let _ = say.send(News::Ended(ended));
        });
        news
    }
}

fn play(say: &Say) {
    say(Step::Checking);
    std::thread::sleep(Duration::from_millis(900));
    for part in 0..=20_u8 {
        say(Step::Unpacking(f32::from(part) / 20.0));
        std::thread::sleep(Duration::from_millis(60));
    }
    say(Step::Placing);
    std::thread::sleep(Duration::from_millis(300));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_only_goes_forward() {
        let steps = [
            Step::Checking.share(0.0),
            Step::Checking.share(1.0),
            Step::Checking.share(60.0),
            Step::Unpacking(0.0).share(0.0),
            Step::Unpacking(1.0).share(0.0),
            Step::Placing.share(0.0),
        ];
        assert!(steps.is_sorted() && steps[5] < 1.0, "{steps:?}");
    }
}

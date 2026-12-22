//! What a line of the palette holds, and what happens when it is chosen.

use std::borrow::Cow;
use std::rc::Rc;

use crucible_kit::Texts;
use crucible_proto::{HostKind, ProjectId, ThreadId};
use crucible_theme::FileIcon;
use rune::{Icon, Tx};

use super::View;
use crate::app::App;
use crate::shortcuts::Shortcut;
use crate::themes::Choice;

type Act = Rc<dyn Fn(&mut App, &'static Texts, &mut Tx)>;
type Go = Rc<dyn Fn(&mut App, &mut Tx)>;

/// Which letters of the title and of what is said beside it stand out, everything else being quieter.
pub type Marks = [Vec<(usize, usize)>; 2];

/// Lines with a name above them.
pub struct Group {
    pub name: Cow<'static, str>,
    pub items: Vec<Item>,
}

pub struct Item {
    /// Stays the same whatever stands around it.
    pub key: String,
    pub sign: Sign,
    /// The thread whose state stands before the title.
    pub of: Option<ThreadId>,
    pub title: String,
    /// The part of the title that stands out.
    pub strong: Option<(usize, usize)>,
    pub marks: Option<Marks>,
    /// What it is found by besides its title.
    pub terms: Vec<String>,
    /// Said beside the title.
    pub about: Option<String>,
    pub below: Option<Below>,
    pub end: End,
    pub off: bool,
    pub shortcut: Option<Shortcut>,
    pub does: Does,
}

#[derive(Clone, Copy)]
pub enum Sign {
    Glyph(&'static Icon),
    Project(ProjectId),
    File(&'static FileIcon),
    /// The picture whose path the item has as its key, and what stands there until it is loaded.
    Picture(ProjectId, &'static FileIcon),
    /// The mark of a server.
    Host(HostKind),
}

/// The second line of an item.
pub enum Below {
    /// Where a project is, and whether it is the one in front.
    Place(ProjectId, bool),
    /// Where a thread is, or why it was found if its title does not say so.
    Thread(ThreadId, Option<Why>),
    /// The name of a project.
    Name(String),
    /// What was said in a thread, and whether the user said it.
    Said(String, bool),
}

/// Which of the things that belong to a thread has the words.
pub struct Why {
    pub of: &'static str,
    pub text: String,
}

/// What stands at the right end.
#[derive(Clone, PartialEq)]
pub enum End {
    Nothing,
    /// When something happened.
    When(String),
    /// Whether it is in use.
    Current,
    /// It is linked already.
    Linked,
    /// A theme, and whether it is in use.
    Theme(Choice, bool),
    /// A box, and whether it is ticked.
    Tick(bool),
    /// Whether this project is pinned.
    Pin(ProjectId, bool),
}

#[derive(Clone)]
pub enum Does {
    Act(Act),
    /// Another list takes the place of this one.
    Open(View),
    /// Something that leaves the palette open.
    Stay(Go),
}

impl Item {
    pub fn new(key: impl Into<String>, sign: Sign, title: impl Into<String>, does: Does) -> Self {
        Self {
            key: key.into(),
            sign,
            of: None,
            title: title.into(),
            strong: None,
            marks: None,
            terms: Vec::new(),
            about: None,
            below: None,
            end: End::Nothing,
            off: false,
            shortcut: None,
            does,
        }
    }

    pub fn act(
        key: impl Into<String>,
        glyph: &'static Icon,
        title: impl Into<String>,
        act: impl Fn(&mut App, &'static Texts, &mut Tx) + 'static,
    ) -> Self {
        Self::new(key, Sign::Glyph(glyph), title, Does::Act(Rc::new(act)))
    }

    pub fn opens(key: impl Into<String>, glyph: &'static Icon, title: impl Into<String>, view: View) -> Self {
        Self::new(key, Sign::Glyph(glyph), title, Does::Open(view))
    }

    pub fn stay(
        key: impl Into<String>,
        glyph: &'static Icon,
        title: impl Into<String>,
        go: impl Fn(&mut App, &mut Tx) + 'static,
    ) -> Self {
        Self::new(key, Sign::Glyph(glyph), title, Does::Stay(Rc::new(go)))
    }

    /// `said` with `name` in the place of its gap, where it stands out.
    pub fn naming(mut self, said: &str, name: &str) -> Self {
        let at = said.find("{}").unwrap_or(said.len());
        self.title = said.replacen("{}", name, 1);
        self.strong = Some((at, at + name.len()));
        self
    }

    pub fn about(mut self, about: impl Into<String>) -> Self {
        self.about = Some(about.into()).filter(|it| !it.is_empty());
        self
    }

    pub fn below(mut self, below: Below) -> Self {
        self.below = Some(below);
        self
    }

    pub fn end(mut self, end: End) -> Self {
        self.end = end;
        self
    }

    pub fn keys(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    /// More words that find it.
    pub fn also(mut self, terms: &[&str]) -> Self {
        self.terms.extend(terms.iter().map(|it| (*it).to_owned()));
        self
    }

    pub fn off(mut self, off: bool) -> Self {
        self.off = off;
        self
    }
}

//! How the user likes to see files, whichever they are.

use serde::{Deserialize, Serialize};

use crate::{Browser, is_outside};

/// Kept from one start to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Habits {
    /// No tree beside the open file.
    pub alone: bool,
    /// How wide the tree is, once the user moved its edge.
    pub wide: Option<f32>,
    /// Markdown is shown as it reads, and not as text.
    pub rendered: bool,
    /// Tables, diagrams, pages, notebooks and drawings are shown as the text they are written in.
    pub as_text: bool,
}

impl Browser {
    pub fn habits(&self) -> Habits {
        self.habits
    }

    pub fn set_habits(&mut self, habits: Habits) {
        self.habits = habits;
    }

    /// Whether the open file is shown as it reads. Where a line is gone to, the text is.
    pub(crate) fn is_rendered(&self) -> bool {
        let chosen = match self.reads() {
            Some(Reads::Markdown) => self.habits.rendered,
            Some(_) => !self.habits.as_text,
            None => false,
        };
        chosen && !self.at_line
    }

    /// Shows the open file as it reads, or its text.
    pub(crate) fn render(&mut self, on: bool) {
        match self.reads() {
            Some(Reads::Markdown) => self.habits.rendered = on,
            Some(_) => self.habits.as_text = !on,
            None => {}
        }
        self.at_line = false;
    }

    pub(crate) fn reads(&self) -> Option<Reads> {
        let path = self.open.as_deref()?;
        // To draw a page, its scripts would run and what lies beside it would be read. Nobody asked for that.
        Reads::of(path).filter(|it| *it != Reads::Page || !is_outside(path))
    }
}

/// What a file can be shown as besides its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reads {
    Markdown,
    Diagram,
    /// HTML.
    Page,
    /// Of Jupyter.
    Notebook,
    /// SVG, which is written as text.
    Picture,
    /// What stands between two of its fields, unless the file says otherwise.
    Table(char),
}

impl Reads {
    pub fn of(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
        Some(match name.rsplit_once('.')?.1 {
            "md" | "mdx" | "markdown" | "mdown" | "mkd" => Self::Markdown,
            "mmd" | "mermaid" => Self::Diagram,
            "html" | "htm" => Self::Page,
            "ipynb" => Self::Notebook,
            "svg" => Self::Picture,
            "csv" => Self::Table(','),
            "tsv" => Self::Table('\t'),
            _ => return None,
        })
    }
}

//! What a page of the browser wants of the user, and what the user answers.

use serde::{Deserialize, Serialize};

use crate::blob::Blob;

/// Something the page waits for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserAsk {
    pub id: u64,
    /// What the page says, or what asks for a login.
    pub text: String,
    #[serde(flatten)]
    pub what: Asking,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "asks", rename_all = "snake_case")]
pub enum Asking {
    /// Only to be read.
    Alert,
    Confirm,
    /// For words, with those that are there already.
    Prompt {
        written: String,
    },
    /// Whether to leave the page although something is not saved.
    Leave,
    Login {
        /// It is asked by a proxy and not by the site.
        proxy: bool,
        realm: String,
    },
    Files {
        many: bool,
        /// What the page takes, as the web writes it: `.png,image/*`.
        accept: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserAnswer {
    pub id: u64,
    pub accept: bool,
    /// The words that were asked for, or the name of a login.
    pub text: String,
    pub password: String,
    pub files: Vec<GivenFile>,
}

/// A file for a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum GivenFile {
    /// It is on the computer of the browser.
    Here {
        path: String,
    },
    Sent {
        name: String,
        data: Blob,
    },
}

/// The options of a menu of the page. Chromium draws that menu where no picture shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrowserChoices {
    pub id: u64,
    pub options: Vec<BrowserChoice>,
    pub chosen: Option<u32>,
    /// Where it belongs, in points of the page.
    pub place: [f32; 4],
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserChoice {
    pub label: String,
    #[serde(default)]
    pub disabled: bool,
}

/// A file a page gave, which waits on the computer of the browser.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserDownload {
    pub id: String,
    pub name: String,
}

/// What became of a picture or a recording that the user asked for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "taken", rename_all = "snake_case")]
pub enum BrowserTaken {
    /// The page is being recorded.
    Films,
    /// It is a file on the computer of the browser, at `path`.
    There {
        file: BrowserDownload,
        path: String,
        film: bool,
        /// The recording ends early, as it got too large.
        #[serde(default)]
        cut: bool,
    },
    Failed {
        said: String,
    },
}

/// What a page is recognised by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserIcon {
    /// Its address. The other pages of the same site have the same icon.
    pub page: String,
    /// A PNG.
    pub picture: Blob,
}

/// Where an agent pointed, in points of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BrowserPointer {
    pub x: f32,
    pub y: f32,
    pub click: bool,
}

/// A part of a downloaded file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilePiece {
    More(Vec<u8>),
    End,
    Failed,
}

/// How an agent wants a tab to look. What is not said stays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserWish {
    /// Wide and high, in points of the page.
    pub size: Option<(u32, u32)>,
    /// As large as its place again.
    pub fill: bool,
    pub colors: Option<BrowserColors>,
}

impl BrowserWish {
    /// What `later` says replaces what was wished before.
    pub fn add(&mut self, later: Self) {
        if later.size.is_some() || later.fill {
            (self.size, self.fill) = (later.size, later.fill);
        }
        self.colors = later.colors.or(self.colors);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserColors {
    Light,
    Dark,
    System,
}

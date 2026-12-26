//! What a page asks for, shown above it: its dialogs, a login, files, the options of a menu, and where to put what
//! it gives. After DevBench, see tools/licenses.toml.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use crucible_kit::{Button, Kind, Look, Size, Sunk, Texts};
use crucible_proto::{
    Asking, Blob, BrowserAnswer, BrowserAsk, BrowserDownload, BrowserInput, GivenFile, ThreadId,
};
use crucible_theme::{font, size};
use rune::{El, FileDialogOptions, TextEdit, Tx, col, el, row, text};
use rune_kit::{Menu, MenuItem, Placement, TextInput};

use super::pointer::CLEAR;
use super::taken::{Came, Taken};
use super::{Browsing, PAGE, lock};
use crate::app::App;
use crate::reason::own;

/// The words of an answer, which are also the name of a login.
const WORDS: &str = "browser-answer";
/// What a page of another computer gets at once. The daemon takes 16 MiB, and the encoding needs a third of it.
const LARGEST: u64 = 11 * 1024 * 1024;

/// What the user writes to answer the question with this number.
pub struct Answering {
    id: Option<u64>,
    text: TextEdit,
    password: TextEdit,
}

impl Default for Answering {
    fn default() -> Self {
        Self { id: None, text: TextEdit::new(""), password: TextEdit::new("") }
    }
}

/// Where a file goes that comes from the computer of the browser.
pub enum Goal {
    File(File, PathBuf),
    /// Into the next message of this thread.
    Message(Option<ThreadId>, Vec<u8>),
}

impl Goal {
    pub fn file(path: PathBuf) -> std::io::Result<Self> {
        Ok(Self::File(File::create(&path)?, path))
    }
}

/// A file that is on its way. What does not come whole does not stay.
pub struct Saving {
    goal: Goal,
    pub name: String,
    pub whole: bool,
}

impl Saving {
    pub fn new(name: &str, goal: Goal) -> Self {
        Self { goal, name: name.to_owned(), whole: false }
    }

    pub fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        match &mut self.goal {
            Goal::File(file, _) => file.write_all(bytes),
            Goal::Message(_, picture) => {
                picture.extend_from_slice(bytes);
                Ok(())
            }
        }
    }

    /// What is for a message.
    pub fn came(&mut self) -> Option<Came> {
        let Goal::Message(thread, picture) = &mut self.goal else { return None };
        Some(Came { thread: *thread, picture: std::mem::take(picture) })
    }
}

impl Drop for Saving {
    fn drop(&mut self) {
        if let Goal::File(_, path) = &self.goal
            && !self.whole
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl App {
    /// What the page wants to be done in the window at once.
    pub fn browser_heard(&mut self, tx: &mut Tx) {
        self.hear_what_was_taken();
        let (ask, copied, opened, lost) = {
            let mut live = lock(&self.browser.live);
            (live.ask.clone(), live.copied.take(), live.opened.take(), live.lost.take())
        };
        if let Some(words) = copied {
            tx.copy(words);
        }
        if let Some(name) = lost {
            self.not_saved(&name);
        }
        let next = lock(&self.browser.live).keep_next();
        if let Some(id) = next {
            self.browser.send(&BrowserInput::Keep { id });
        }
        let id = ask.as_ref().map(|it| it.id);
        if id != self.browser.answering.id {
            let words = match ask.map(|it| it.what) {
                Some(Asking::Prompt { written }) => Some(written),
                Some(Asking::Login { .. }) => Some(String::new()),
                _ => None,
            };
            let writes = words.is_some();
            let text = TextEdit::new(words.unwrap_or_default());
            self.browser.answering = Answering { id, text, ..Answering::default() };
            if writes {
                tx.focus(WORDS, false);
            }
        }
        if let Some(tab) = opened {
            self.show_browser_tab(tab);
        }
        let agent = lock(&self.browser.live).agent.map(|it| it.since.elapsed());
        if let Some(left) = agent.and_then(|it| CLEAR.checked_sub(it)) {
            tx.wake_after(left);
        }
    }

    pub(super) fn not_saved(&mut self, name: &str) {
        let said = self.texts(self.language.as_deref()).browser_not_saved.replace("{name}", name);
        self.problem = Some(own(&said));
    }

    fn answer_page(&mut self, answer: BrowserAnswer) {
        lock(&self.browser.live).ask = None;
        self.browser.send(&BrowserInput::Answer(answer));
    }

    fn accept_page(&mut self) {
        let Answering { id: Some(id), text, password } = &self.browser.answering else { return };
        let (text, password) = (text.text.to_string(), password.text.to_string());
        self.answer_page(BrowserAnswer { id: *id, accept: true, text, password, files: Vec::new() });
    }

    fn give_files(&mut self, id: u64, many: bool, tx: &mut Tx) {
        let here = self.browser.place.as_ref().is_some_and(|it| it.0.is_none());
        let options = FileDialogOptions::default();
        let taken = move |app: &mut App, chosen: Vec<PathBuf>| {
            let files = match if here { Ok(Some(named(&chosen))) } else { sent(&chosen) } {
                Ok(Some(files)) if files.is_empty() => return,
                Ok(Some(files)) => files,
                Ok(None) => {
                    app.problem = Some(own(&app.texts(app.language.as_deref()).browser_files_too_large));
                    return;
                }
                Err(error) => return app.problem = Some(own(&error)),
            };
            app.answer_page(BrowserAnswer { id, accept: true, files, ..BrowserAnswer::default() });
        };
        if many {
            tx.open_files(options, move |app: &mut App, chosen, _| match chosen {
                Ok(chosen) => taken(app, chosen.unwrap_or_default()),
                Err(error) => app.problem = Some(own(&error)),
            });
        } else {
            tx.open_file(options, move |app: &mut App, chosen, _| match chosen {
                Ok(chosen) => taken(app, chosen.into_iter().collect()),
                Err(error) => app.problem = Some(own(&error)),
            });
        }
    }

    pub(super) fn save_download(&mut self, given: BrowserDownload, tx: &mut Tx) {
        let options =
            FileDialogOptions { file_name: Some(given.name.clone()), ..FileDialogOptions::default() };
        tx.save_file(options, move |app: &mut App, chosen, _| {
            let file = match chosen {
                Ok(None) => return,
                Ok(Some(path)) => Goal::file(path).map(|it| Saving::new(&given.name, it)),
                Err(error) => return app.problem = Some(own(&error)),
            };
            match file {
                Ok(saving) => {
                    let mut live = lock(&app.browser.live);
                    live.downloaded.retain(|it| it.id != given.id);
                    live.taken.retain(|it| it.file.id != given.id);
                    let now = live.keep(&given.id, saving);
                    drop(live);
                    if let Some(id) = now {
                        app.browser.send(&BrowserInput::Keep { id });
                    }
                }
                Err(error) => app.problem = Some(own(&error)),
            }
        });
    }
}

fn named(files: &[PathBuf]) -> Vec<GivenFile> {
    files.iter().map(|it| GivenFile::Here { path: it.to_string_lossy().into_owned() }).collect()
}

/// `None` if they are too large together.
fn sent(files: &[PathBuf]) -> std::io::Result<Option<Vec<GivenFile>>> {
    let sizes =
        files.iter().map(|it| Ok(std::fs::metadata(it)?.len())).collect::<std::io::Result<Vec<_>>>()?;
    if sizes.iter().sum::<u64>() > LARGEST {
        return Ok(None);
    }
    let read = |it: &PathBuf| {
        let name = Path::file_name(it).unwrap_or_default().to_string_lossy().into_owned();
        Ok(GivenFile::Sent { name, data: Blob(std::fs::read(it)?) })
    };
    files.iter().map(read).collect::<std::io::Result<Vec<_>>>().map(Some)
}

/// The question or else the newest file, above the page.
pub(super) fn above(
    browsing: &Browsing,
    ask: Option<&BrowserAsk>,
    given: Option<&BrowserDownload>,
    taken: Option<&Taken>,
    look: &Look,
) -> Option<El> {
    match (ask, given, taken) {
        (Some(ask), ..) => Some(question(browsing, ask, look)),
        (None, Some(given), _) => Some(download(browsing, given, look)),
        (None, None, Some(taken)) => Some(taken.shown(browsing, look)),
        (None, None, None) => None,
    }
}

fn question(browsing: &Browsing, ask: &BrowserAsk, look: &Look) -> El {
    let (texts, id) = (look.texts, ask.id);
    let refuse = move |app: &mut App| app.answer_page(BrowserAnswer { id, ..BrowserAnswer::default() });
    if let Asking::Files { many, .. } = ask.what {
        let (said, act) = if many {
            (texts.browser_asks_files, texts.browser_choose_files)
        } else {
            (texts.browser_asks_file, texts.browser_choose_file)
        };
        let no = Button::new(texts.cancel).size(Size::Sm).build(look, refuse);
        let choose = move |app: &mut App, tx: &mut Tx| app.give_files(id, many, tx);
        let yes = Button::new(act).kind(Kind::Main).size(Size::Sm).build(look, choose);
        let acts = [("no", no), ("yes", yes)];
        return shown(browsing, texts.browser_files, said.to_owned(), Vec::new(), acts, look);
    }
    let fields = match ask.what {
        Asking::Prompt { .. } => vec![field(browsing, WORDS, texts.browser_answer, "", look)],
        Asking::Login { .. } => vec![
            field(browsing, WORDS, texts.browser_user, texts.browser_user, look),
            field(browsing, "browser-password", texts.browser_password, texts.browser_password, look),
        ],
        _ => Vec::new(),
    };
    let no = Button::new(texts.browser_dismiss).size(Size::Sm).build(look, refuse);
    let yes = Button::new(texts.browser_accept).kind(Kind::Main).size(Size::Sm);
    let yes = yes.build(look, App::accept_page);
    shown(browsing, texts.browser_dialog, words(ask, texts), fields, [("no", no), ("yes", yes)], look)
}

fn words(ask: &BrowserAsk, texts: &Texts) -> String {
    match &ask.what {
        Asking::Leave => texts.browser_leave.to_owned(),
        Asking::Login { proxy, realm } => {
            let who = if *proxy { texts.browser_login_proxy } else { texts.browser_login };
            let who = who.replace("{origin}", &ask.text);
            if realm.is_empty() {
                who
            } else {
                format!("{who} {}", texts.browser_realm.replace("{realm}", realm))
            }
        }
        _ => ask.text.clone(),
    }
}

fn field(browsing: &Browsing, key: &'static str, name: &str, hint: &str, look: &Look) -> El {
    let answering = &browsing.answering;
    let input = TextInput::new(if key == WORDS { &answering.text } else { &answering.password });
    let input = if key == WORDS { input } else { input.secure() };
    input
        .label(name)
        .placeholder(hint)
        .width(None)
        .on_edit(move |app: &mut App| {
            let answering = &mut app.browser.answering;
            if key == WORDS { &mut answering.text } else { &mut answering.password }
        })
        .on_submit(|app: &mut App, _| app.accept_page())
        .build(&look.theme.kit)
        .sunk_line(look)
        .key(key)
}

fn download(browsing: &Browsing, given: &BrowserDownload, look: &Look) -> El {
    let texts = look.texts;
    let (id, wanted) = (given.id.clone(), given.clone());
    let no = Button::new(texts.browser_dismiss).size(Size::Sm).build(look, move |app: &mut App| {
        lock(&app.browser.live).downloaded.retain(|it| it.id != id);
    });
    let save = move |app: &mut App, tx: &mut Tx| app.save_download(wanted.clone(), tx);
    let yes = Button::new(texts.save).kind(Kind::Main).size(Size::Sm).build(look, save);
    let said = texts.browser_downloaded.replace("{name}", &given.name);
    shown(browsing, texts.browser_dialog, said, Vec::new(), [("no", no), ("yes", yes)], look)
}

/// The box along the top of the page.
pub(super) fn shown(
    browsing: &Browsing,
    name: &str,
    said: String,
    fields: Vec<El>,
    acts: impl IntoIterator<Item = (&'static str, El)>,
    look: &Look,
) -> El {
    const INSET: f32 = 8.0;
    let t = &look.theme.t;
    let said = text(said).key("said").font(font::UI).color(t.foreground).wrap().wrap_anywhere().w_full();
    let card = col()
        .key("browser-asks")
        .role("dialog")
        .label(name.to_owned())
        .absolute(INSET, INSET)
        .w((browsing.place_wide() - 2.0 * INSET).max(0.0))
        .padding(12.0)
        .gap(8.0)
        .radius(size::POPUP_RADIUS)
        .fill(t.background)
        .border(1.0, t.border)
        .child(said)
        .children(fields)
        .child(
            row()
                .key("acts")
                .w_full()
                .gap(8.0)
                .justify_end()
                .children(acts.into_iter().map(|(key, act)| act.key(key))),
        );
    look.theme.kit.elevate(card, &look.theme.kit.elevation.floating)
}

/// The options of a menu of the page, where that menu is.
pub(super) fn choices(browsing: &Browsing, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let choices = lock(&browsing.live).choices.clone()?;
    let ([x, y, wide, high], times) = (choices.place, browsing.shown_at());
    let (left, above) = browsing.corner();
    let (wide, high) = ((wide * times).max(1.0), (high * times).max(1.0));
    let place = el().key("menu-place").size(wide, high).label(look.texts.browser_choices);
    let menu = Menu::new("page-choices")
        .label(look.texts.browser_choices)
        .trigger(place)
        .placement(Placement::BottomStart)
        .gutter(0.0)
        .min_width(wide)
        .focus_return(PAGE)
        .open(true)
        .on_toggle(|app: &mut App| lock(&app.browser.live).choices = None);
    let id = choices.id;
    let menu = choices.options.into_iter().enumerate().fold(menu, |menu, (at, option)| {
        let at = at as u32;
        menu.item(
            MenuItem::new(option.label)
                .key(format!("choice-{at}"))
                .radio(choices.chosen == Some(at))
                .aria_disabled(option.disabled)
                .on_select(move |app: &mut App| {
                    lock(&app.browser.live).choices = None;
                    app.browser.send(&BrowserInput::Choose { id, at });
                }),
        )
    });
    let place = menu.build(&look.theme.kit, layer);
    Some(el().key("page-menu").absolute(left + x * times, above + y * times).size(wide, high).child(place))
}

#[cfg(test)]
impl Browsing {
    pub fn answered(&self) -> &str {
        &self.answering.text.text
    }
}

//! What the word at the caret offers: commands after a slash, files after an at sign, skills after a dollar sign and
//! pull requests after a number sign.

mod card;
mod named;
mod own;
mod search;

use crucible_kit::Texts;
use crucible_proto::{
    Failure, NamedMachine, NamedModel, NamedThread, ProjectId, Pull, PullQuery, Skill, TerminalPlace,
    ThreadId, ThreadState,
};
use rune::{Key, KeyEvent, Tx};

use crate::app::App;
use crate::field::chips;
use crate::link::{PullsAsked, PullsFound};

pub use card::{INSET, card, from_behind};
pub use own::Own;

/// More files than these are found by writing on.
const MOST: usize = 50;
/// So many pull requests are asked for.
const MANY: u16 = 50;
/// The same as [`MOST`] for pull requests.
const PULLS: usize = 12;
const THREADS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Command,
    File,
    Skill,
    Pull,
}

/// The word that the caret is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Word<'a> {
    sign: Sign,
    /// Where the sign is.
    start: usize,
    /// What follows it.
    word: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    Own(Own),
    /// Of [`App::known_skills`], as are the skills.
    Command(usize),
    Skill(usize),
    File(String),
    Folder(String),
    Pull(u64),
    Thread(ThreadId),
    /// One that the agent may use, by its id.
    Machine(String),
    /// By the account that runs it and its id.
    Model(String, String),
    Project(ProjectId),
}

/// What can be offered, and where the keyboard is in it.
#[derive(Default)]
pub struct Menus {
    /// The files, and whose they are. They are asked for again with every at sign.
    files: Option<(TerminalPlace, Vec<String>)>,
    pulls: Pulls,
    line: usize,
    /// The word when the line was chosen. Another one starts at the first line.
    word: String,
    /// Which list was closed, by where its sign is.
    closed: Option<(Sign, usize)>,
}

#[derive(Default)]
struct Pulls {
    of: Option<ProjectId>,
    /// Those that wait and those that ended come one after the other.
    awaited: u8,
    known: Vec<Pull>,
    failed: bool,
}

/// What an amount consists of, such as `$20k` or `$5-10/month`.
fn amount(word: &str) -> bool {
    let number = word.trim_start_matches('.');
    number.starts_with(|it: char| it.is_ascii_digit())
        && number.trim_start_matches(|it: char| it.is_ascii_digit() || ",._-+/%".contains(it)).len() < 3
}

/// Whether the word names a line already, as in `table.rs:12`.
fn names_a_line(word: &str) -> bool {
    word.rsplit_once(':')
        .is_some_and(|(file, line)| !file.is_empty() && line.starts_with(|it: char| it.is_ascii_digit()))
}

fn word_at(written: &str, caret: usize) -> Option<Word<'_>> {
    let before = written.get(..caret)?;
    let start = before
        .char_indices()
        .rev()
        .find(|(_, it)| it.is_whitespace())
        .map_or(0, |(at, it)| at + it.len_utf8());
    let token = &before[start..];
    let whole = written[start..].split(char::is_whitespace).next().unwrap_or_default();
    let (sign, start, word) = if let Some(word) = token.strip_prefix('/') {
        // With a second one it is a path.
        if whole[1..].contains(['/', '\\']) {
            return None;
        }
        (Sign::Command, start, word)
    } else if let Some(word) = token.strip_prefix('$') {
        if amount(word) {
            return None;
        }
        (Sign::Skill, start, word)
    } else if let Some(word) = token.strip_prefix('@') {
        if names_a_line(word) {
            return None;
        }
        (Sign::File, start, word)
    } else {
        let bracket = token.len() - token.trim_start_matches(['(', '[', '{']).len();
        let word = token[bracket..].strip_prefix('#')?;
        // Two of them begin a heading.
        if !word.chars().all(|it| it.is_alphanumeric() || "_-".contains(it)) {
            return None;
        }
        (Sign::Pull, start + bracket, word)
    };
    Some(Word { sign, start, word })
}

impl App {
    /// Whether a sign in the field asks for something to choose.
    pub fn offers_anything(&self) -> bool {
        self.asked_for().is_some()
    }

    fn asked_for(&self) -> Option<Word<'_>> {
        let draft = self.draft();
        let word = word_at(&draft.text, draft.focus).filter(|_| draft.anchor == draft.focus)?;
        let closed = self.menus.closed == Some((word.sign, word.start));
        // What is written now answers the agent, which takes no commands.
        let answers = word.sign != Sign::File && self.asked().is_some();
        (!closed && !answers).then_some(word)
    }

    fn mention_place(&self) -> Option<TerminalPlace> {
        match self.open {
            Some(thread) => Some(TerminalPlace::Thread { thread }),
            None => self.project().map(|project| TerminalPlace::Project { project }),
        }
    }

    /// The files that can be named, as far as they are known.
    pub fn namable_files(&self) -> Option<&[String]> {
        let (of, paths) = self.menus.files.as_ref()?;
        (Some(*of) == self.mention_place()).then_some(paths)
    }

    pub fn look_at_namable(&self) {
        if let (Some(place), Some(link)) = (self.mention_place(), &self.link) {
            link.mentionable(place);
        }
    }

    pub fn can_mention(&self) -> bool {
        self.mention_place().is_some()
    }

    pub fn mentionable(&mut self, place: TerminalPlace, paths: Vec<String>) {
        self.pictures_known(place, &paths);
        if self.mention_place() == Some(place) {
            self.menus.files = Some((place, paths));
        }
    }

    /// What the agent of the open thread can do, or the one that a new thread would get.
    fn skills_of(&self) -> Option<(String, Option<ProjectId>)> {
        let project = if self.open.is_some() { self.thread()?.project } else { self.project() };
        Some((self.account()?.id.clone(), project))
    }

    pub fn known_skills(&self) -> &[Skill] {
        self.skills_of().and_then(|it| self.skills.get(&it)).map_or(&[], Vec::as_slice)
    }

    pub fn look_at_skills(&self) {
        if let (Some((account, project)), Some(link)) = (self.skills_of(), &self.link) {
            link.skills(account, project);
        }
    }

    fn named_project(&self) -> Option<ProjectId> {
        if self.open.is_some() { self.thread()?.project } else { self.project() }
    }

    /// Asks for what a sign offers as soon as it is written, since it may have changed.
    fn look_at_offers(&mut self, sign: Sign) {
        let Some(link) = &self.link else { return };
        match sign {
            Sign::Command | Sign::Skill => self.look_at_skills(),
            Sign::File => {
                self.look_at_namable();
                self.ask_hosts_of(self.home_here().as_deref());
            }
            Sign::Pull => {
                let Some(project) = self.named_project() else { return };
                if self.menus.pulls.awaited == 0 {
                    for query in [PullQuery::open(), PullQuery::ended()] {
                        link.pulls(project, PullsAsked { query, most: MANY });
                    }
                    let known = std::mem::take(&mut self.menus.pulls);
                    let known = if known.of == Some(project) { known.known } else { Vec::new() };
                    self.menus.pulls = Pulls { of: Some(project), awaited: 2, known, failed: false };
                }
            }
        }
    }

    pub fn namable_pulls(
        &mut self,
        project: ProjectId,
        asked: &PullsAsked,
        result: &Result<PullsFound, Failure>,
    ) {
        let ended = asked.query == PullQuery::ended();
        if !ended && asked.query != PullQuery::open() {
            return;
        }
        let pulls = &mut self.menus.pulls;
        if *pulls.of.get_or_insert(project) != project {
            return;
        }
        pulls.awaited = pulls.awaited.saturating_sub(1);
        match result {
            Ok(found) => {
                pulls.known.retain(|it| !found.pulls.iter().any(|new| new.number == it.number));
                // Those that wait come first.
                let at = if ended { pulls.known.len() } else { 0 };
                pulls.known.splice(at..at, found.pulls.iter().cloned());
            }
            Err(_) => pulls.failed = true,
        }
    }

    fn offers(&self, asked: Word, texts: &Texts) -> Vec<Offer> {
        let word = asked.word.to_lowercase();
        match asked.sign {
            Sign::Command => self.commands(&word, self.draft().text[..asked.start].trim().is_empty(), texts),
            Sign::Skill => self.skills_like(&word),
            Sign::File => {
                let mut all = self.threads_like(&word);
                all.extend(self.machines_like(&word));
                all.extend(self.models_like(&word));
                all.extend(self.projects_like(&word));
                all.extend(self.namable_files().into_iter().flat_map(|it| search::files(it, &word, MOST)));
                all
            }
            Sign::Pull => {
                let pulls = &self.menus.pulls;
                let known = pulls.known.iter().filter(|_| pulls.of == self.named_project());
                let known = known.filter(|it| {
                    let number = it.number.to_string();
                    number.starts_with(&word) || it.title.to_lowercase().contains(&word)
                });
                known.take(PULLS).map(|it| Offer::Pull(it.number)).collect()
            }
        }
    }

    /// Other threads of the same project, since the agent can read those. The at sign alone is for files.
    fn threads_like(&self, word: &str) -> Vec<Offer> {
        let project = self.named_project();
        if word.is_empty() || project.is_none() {
            return Vec::new();
        }
        let others = self.state.threads.values().filter(|it| {
            it.project == project
                && Some(it.id) != self.open
                && it.state != ThreadState::Archived
                && it.gone.is_none()
                && !it.title.is_empty()
                && !self.tasks.contains_key(&it.id)
                && it.side.is_none_or(|of| Some(of) == self.open)
        });
        let mut others: Vec<_> = others.collect();
        others.sort_by_key(|it| std::cmp::Reverse(it.updated));
        let others = others.into_iter().map(|it| (it.id, it.title.as_str()));
        search::threads(others, word, THREADS)
    }

    fn skills_like(&self, word: &str) -> Vec<Offer> {
        let skills = self.known_skills().iter().enumerate();
        let skills = skills.filter(|(_, it)| it.source.is_some() && !it.switched_off);
        search::ranked(skills.map(|(at, it)| (Offer::Skill(at), it.name.as_str(), it.detail.as_str())), word)
    }

    /// Crucible's own come first, then those of the agent and its skills.
    fn commands(&self, word: &str, starts: bool, texts: &Texts) -> Vec<Offer> {
        let own = Own::ALL.into_iter().filter(|it| self.has(*it) && (starts || *it == Own::Model));
        let own = own.map(|it| (Offer::Own(it), it.name(), it.detail(self, texts)));
        let theirs = self.known_skills().iter().enumerate();
        let theirs = theirs.filter(|(_, it)| starts && it.source.is_none());
        // One that Crucible also has would do the same.
        let theirs = theirs.filter(|(_, it)| Own::ALL.iter().all(|own| own.name() != it.name));
        let theirs = theirs.map(|(at, it)| (Offer::Command(at), it.name.as_str(), it.detail.as_str()));
        let mut found = search::ranked(own.chain(theirs), word);
        if self.settings.skills_in_slash {
            let word = word.strip_prefix("skill:").unwrap_or(word);
            found.extend(self.skills_like(if "skill".starts_with(word) { "" } else { word }));
        }
        found
    }

    fn menu_line(&self, word: &str) -> usize {
        if self.menus.word == word { self.menus.line } else { 0 }
    }

    fn point_at_offer(&mut self, line: usize) {
        self.menus.word = self.asked_for().map(|it| it.word.to_owned()).unwrap_or_default();
        self.menus.line = line;
    }

    /// While something is offered, the arrows, Enter and Tab belong to it. The caret stays in the text.
    pub fn menu_key(&mut self, key: &KeyEvent, texts: &Texts, tx: &mut Tx) -> bool {
        if let Key::Text(typed) = &key.key {
            let sign = match typed.as_str() {
                "/" => Sign::Command,
                "@" => Sign::File,
                "$" => Sign::Skill,
                "#" => Sign::Pull,
                _ => return false,
            };
            self.menus.closed = None;
            self.look_at_offers(sign);
            return false;
        }
        let Some(asked) = self.asked_for() else { return false };
        let (closes, line) = ((asked.sign, asked.start), self.menu_line(asked.word));
        let offers = self.offers(asked, texts);
        if key.key == Key::Escape {
            self.menus.closed = Some(closes);
            return true;
        }
        let Some(last) = offers.len().checked_sub(1) else { return false };
        let line = line.min(last);
        match key.key {
            Key::Up | Key::Down => {
                let next = match key.key {
                    Key::Up => line.checked_sub(1).unwrap_or(last),
                    _ if line == last => 0,
                    _ => line + 1,
                };
                self.point_at_offer(next);
                tx.scroll_into_view(card::line_key(next));
            }
            Key::Enter | Key::Tab if !key.mods.shift => self.take_offer(&offers[line], tx),
            _ => return false,
        }
        true
    }

    fn take_offer(&mut self, offer: &Offer, tx: &mut Tx) {
        let Some(start) = self.asked_for().map(|it| it.start) else { return };
        if matches!(offer, Offer::Own(own) if self.waits(*own)) {
            return;
        }
        let skill = |at: usize| self.known_skills().get(at);
        let words = match offer {
            Offer::Own(own @ (Own::Side | Own::Btw | Own::Goal)) => format!("/{} ", own.name()),
            Offer::Own(_) => String::new(),
            Offer::Command(at) => skill(*at).map_or_else(String::new, |it| format!("{} ", it.text)),
            Offer::Skill(at) => skill(*at).map_or_else(String::new, |it| format!("${} ", it.name)),
            Offer::File(path) | Offer::Folder(path) => chips::file(path) + " ",
            Offer::Pull(number) => format!("#{number} "),
            Offer::Thread(id) => {
                let title = self.state.threads.get(id).map(|it| it.title.clone()).unwrap_or_default();
                // An answer is given in plain words.
                if self.question().is_some() {
                    title + " "
                } else {
                    NamedThread { thread: *id, title }.written() + " "
                }
            }
            Offer::Machine(id) => {
                let name = self.machine_named(id).map_or_else(|| id.clone(), |it| it.name.clone());
                NamedMachine { id: id.clone(), name }.written() + " "
            }
            Offer::Model(account, model) => {
                let name = self.model_named(account, model).map(|it| it.1.name.clone());
                let name = name.unwrap_or_else(|| model.clone());
                if self.question().is_some() {
                    name + " "
                } else {
                    NamedModel { account: account.clone(), model: model.clone(), name }.written() + " "
                }
            }
            Offer::Project(id) => {
                let root =
                    self.state.projects.get(id).map(|it| it.root.replace('\\', "/")).unwrap_or_default();
                chips::file(&format!("{}/", root.trim_end_matches('/'))) + " "
            }
        };
        let chip = !matches!(offer, Offer::Own(_) | Offer::Command(_) | Offer::Pull(_));
        // An answer is given in plain words.
        let chip = chip && self.question().is_none();
        let draft = self.draft_mut();
        draft.anchor = start;
        if chip {
            let (from, to) = draft.range();
            draft.undo_group(|draft| {
                chips::put(draft, from..to, words.trim_end());
                draft.insert(" ");
            });
        } else {
            draft.insert(&words);
        }
        self.menus.line = 0;
        if let Offer::Own(own) = offer {
            self.do_own(*own, tx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_at_the_start_of_a_word_asks_for_something() {
        let asked = |written: &str| {
            let caret = written.find('|').expect("a caret");
            let written = written.replace('|', "");
            word_at(&written, caret).map(|it| (it.sign, it.start, it.word.to_owned()))
        };
        assert_eq!(asked("/mo|"), Some((Sign::Command, 0, "mo".into())));
        assert_eq!(asked("Use /|"), Some((Sign::Command, 4, String::new())));
        assert_eq!(asked("Warum @src/ma|in"), Some((Sign::File, 6, "src/ma".into())));
        assert_eq!(asked("a\u{a0}@b|"), Some((Sign::File, 3, "b".into())));
        assert_eq!(asked("with $no|"), Some((Sign::Skill, 5, "no".into())));
        assert_eq!(asked("see (#12|)"), Some((Sign::Pull, 5, "12".into())));
        // Paths, amounts, lines, addresses and headings are none.
        for written in
            ["/usr/a|", "/us|r/a", "$20|", "$5-10|", "$20/m|", "@a.rs:12|", "me@home|", "##|", "x#1|", "|/"]
        {
            assert_eq!(asked(written), None, "{written}");
        }
    }
}

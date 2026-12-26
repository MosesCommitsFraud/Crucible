//! New threads that were begun and not sent. Each has a row above the threads, until it is sent or discarded.
//! After DevBench, see tools/licenses.toml.

use crucible_proto::{Attachment, Chosen, Origin, ProjectId, ThreadId, Time, WorkOn};
use rune::{TextEdit, Tx};
use serde::{Deserialize, Serialize};

use crate::app::{App, Notice, Setup};
use crate::attach::Attached;
use crate::others::Thing;
use crate::overview::{self, Grouping, Section};

/// What a new thread is to start with, as far as it was chosen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Start {
    account: Option<String>,
    setup: Setup,
    wished: bool,
    stands_in: Option<Chosen>,
    apart: bool,
    base: Option<String>,
    on_branch: Option<String>,
    origin: Option<Origin>,
    beside: Option<ThreadId>,
    remote: Option<bool>,
    work_on: Option<WorkOn>,
}

/// One that was begun.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unsent {
    /// Only to tell it from others. The thread gets one of its own.
    pub id: ThreadId,
    #[serde(default)]
    pub project: Option<ProjectId>,
    /// Whether it gets an empty folder instead of a project.
    #[serde(default)]
    pub free: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub files: Vec<Attachment>,
    /// How many images the daemon has not taken yet.
    #[serde(skip)]
    pending: usize,
    /// How many keys wait at it.
    #[serde(skip)]
    keys: usize,
    pub begun: Time,
    #[serde(default)]
    start: Start,
}

impl Unsent {
    /// Its first line, or how much is attached.
    pub fn said(&self, texts: &crucible_kit::Texts) -> String {
        let first = self.text.lines().map(str::trim).find(|it| !it.is_empty());
        match first {
            Some(first) => first.to_owned(),
            // It is only there because something is dictated for it.
            None if self.is_empty() => texts.voice_recording.to_owned(),
            None => (texts.attached_count)(self.files.len() + self.pending + self.keys),
        }
    }

    fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.files.is_empty() && self.pending == 0 && self.keys == 0
    }

    pub fn branch(&self) -> Option<&String> {
        self.start.on_branch.as_ref().or(self.start.base.as_ref())
    }
}

pub struct Drafts {
    /// The latest first. The one that is being written keeps the row it had when it was opened.
    kept: Vec<Unsent>,
    /// The one in the field while no thread is open.
    writing: ThreadId,
    begun: Time,
}

impl Drafts {
    pub fn new(now: Time) -> Self {
        Self { kept: Vec::new(), writing: ThreadId::new(), begun: now }
    }

    pub fn get(&self, id: ThreadId) -> Option<&Unsent> {
        self.kept.iter().find(|it| it.id == id)
    }

    /// The latest first.
    fn put(&mut self, it: Unsent) {
        match self.kept.iter().position(|known| known.id == it.id) {
            Some(at) => self.kept[at] = it,
            None => {
                let at = self.kept.iter().position(|known| known.begun < it.begun);
                self.kept.insert(at.unwrap_or(self.kept.len()), it);
            }
        }
    }

    fn drop(&mut self, id: ThreadId) -> Option<Unsent> {
        let at = self.kept.iter().position(|it| it.id == id)?;
        Some(self.kept.remove(at))
    }
}

/// What was discarded last, to take it back.
pub enum Dropped {
    /// And whether it was in the field.
    New(Box<Unsent>, bool),
    Of(ThreadId, String, Vec<Attachment>),
}

impl App {
    pub fn writing_id(&self) -> ThreadId {
        self.unsent.writing
    }

    /// The words of one that is not in the field.
    pub fn unsent_words(&mut self, id: ThreadId) -> Option<&mut String> {
        self.unsent.kept.iter_mut().find(|it| it.id == id).map(|it| &mut it.text)
    }

    /// A key of one that is not in the field is safe, and its words name it.
    pub fn unsent_key_kept(&mut self, id: ThreadId) -> Option<&mut String> {
        let it = self.unsent.kept.iter_mut().find(|it| it.id == id)?;
        it.keys = it.keys.saturating_sub(1);
        Some(&mut it.text)
    }

    /// Takes the row of one away that was only there for something that was to be said.
    pub fn drop_if_empty(&mut self, id: ThreadId) {
        if self.unsent.get(id).is_some_and(Unsent::is_empty) {
            self.unsent.drop(id);
        }
    }

    /// Whether this is the new thread that is being written.
    pub fn is_writing(&self, id: ThreadId) -> bool {
        self.open.is_none() && self.board.is_none() && self.unsent.writing == id
    }

    /// The new thread in the field, if there is anything in it.
    fn written_now(&self) -> Option<Unsent> {
        let attached = self.attached.get(&None);
        let it = Unsent {
            id: self.unsent.writing,
            // Right after the start the projects are not known yet.
            project: self.project().or(self.project.filter(|_| !self.free)),
            free: self.free,
            text: self.draft_of(None).unwrap_or_default(),
            files: attached.map(|it| it.files.clone()).unwrap_or_default(),
            pending: attached.map_or(0, |it| it.pending),
            keys: self.pasted.of(None).len(),
            begun: self.unsent.begun,
            start: Start {
                account: self.account.clone(),
                setup: self.setup.clone(),
                wished: self.wished,
                stands_in: self.stands_in.clone(),
                apart: self.apart,
                base: self.base.clone(),
                on_branch: self.on_branch.clone(),
                origin: self.origin,
                beside: self.beside,
                remote: self.remote,
                work_on: self.work_on.clone(),
            },
        };
        (!it.is_empty() || self.voice.is_for_unsent(it.id)).then_some(it)
    }

    /// Which one is being written, if there is anything in it.
    pub fn written_draft(&self) -> Option<ThreadId> {
        let any = self.draft_of(None).is_some()
            || self.attached.get(&None).is_some_and(|it| it.pending > 0 || !it.files.is_empty())
            || !self.pasted.of(None).is_empty();
        (self.open.is_none() && any).then_some(self.unsent.writing)
    }

    /// Puts what is written for a new thread into its row, which leaves an empty field.
    pub fn leave_unsent(&mut self) {
        if self.open.is_some() {
            return;
        }
        let Some(it) = self.written_now() else {
            // Whoever empties it does not want it any more.
            let writing = self.unsent.writing;
            self.unsent.drop(writing);
            return;
        };
        self.unsent.put(it);
        self.fresh_unsent();
    }

    /// The next one, with nothing in it.
    fn fresh_unsent(&mut self) {
        let focused = self.drafts.remove(&None).is_some_and(|it| it.focused);
        if focused {
            let mut empty = TextEdit::new("");
            empty.focused = true;
            self.drafts.insert(None, empty);
        }
        self.attached.remove(&None);
        self.pasted.shift(None, Some(self.unsent.writing));
        (self.unsent.writing, self.unsent.begun) = (ThreadId::new(), (self.clock)());
    }

    /// It is a thread now.
    pub fn unsent_is_sent(&mut self) {
        let writing = self.unsent.writing;
        self.unsent.drop(writing);
        (self.unsent.writing, self.unsent.begun) = (ThreadId::new(), (self.clock)());
    }

    /// Goes on with one of them.
    pub fn open_unsent(&mut self, id: ThreadId) {
        if self.is_writing(id) {
            self.page = None;
            return;
        }
        let Some(it) = self.unsent.get(id).cloned() else { return };
        self.new_thread(it.project);
        if it.free {
            self.choose_project(None);
        }
        self.take_up(it);
        self.look_at_skills();
    }

    fn take_up(&mut self, it: Unsent) {
        (self.unsent.writing, self.unsent.begun) = (it.id, it.begun);
        let focused = self.drafts.get(&None).is_some_and(|it| it.focused);
        let mut edit = self.editing(it.text);
        edit.focused = focused;
        self.drafts.insert(None, edit);
        self.attached.insert(None, Attached { files: it.files, pending: it.pending });
        self.pasted.shift(Some(it.id), None);
        let start = it.start;
        (self.account, self.setup) = (start.account, start.setup);
        (self.wished, self.stands_in) = (start.wished, start.stands_in);
        (self.apart, self.base) = (start.apart, start.base);
        (self.on_branch, self.origin) = (start.on_branch, start.origin);
        (self.beside, self.remote) = (start.beside, start.remote);
        self.work_on = start.work_on;
    }

    /// Those that the list shows, the latest first.
    pub fn listed_unsent(&self) -> Vec<&Unsent> {
        if !self.list.search.text.trim().is_empty() {
            return Vec::new();
        }
        let only = self.limits();
        let hidden = |it: Option<ProjectId>| match it {
            Some(project) => self.leaves_out(Thing::Project(project)),
            None => only.without.contains(&None),
        };
        self.unsent.kept.iter().filter(|it| only.has_project(it.project) && !hidden(it.project)).collect()
    }

    /// Those of them that have a row now. Where their part of the list is folded that is only the one in the field.
    pub fn unfolded_unsent(&self) -> Vec<&Unsent> {
        let mut drafts = self.listed_unsent();
        if overview::grouping(self) == Grouping::State && self.list.folded.contains(&Section::Drafts) {
            drafts.retain(|it| self.is_writing(it.id));
        }
        drafts
    }

    /// All rows that can be gone to, from top to bottom.
    pub fn listed_rows(&self) -> Vec<ThreadId> {
        let mut rows: Vec<_> = overview::listed(self).into_iter().map(|it| it.id).collect();
        let at = overview::above_drafts(self);
        rows.splice(at..at, self.unfolded_unsent().into_iter().map(|it| it.id));
        rows
    }

    /// The row one is at.
    pub fn row_here(&self) -> Option<ThreadId> {
        self.open.or_else(|| Some(self.unsent.writing).filter(|it| self.is_writing(*it)))
    }

    /// Opens a thread or a new one, to write in it.
    pub fn go_to_row(&mut self, id: ThreadId, tx: &mut Tx) {
        if self.unsent.get(id).is_some() {
            self.open_unsent(id);
        } else {
            self.open(id);
        }
        self.write(tx);
    }

    /// Whether something was written in a thread and not sent.
    pub fn has_unsent(&self, thread: ThreadId) -> bool {
        self.draft_of(Some(thread)).is_some() || !self.own_files(Some(thread)).is_empty()
    }

    pub fn discard_unsent(&mut self, id: ThreadId) {
        let here = self.is_writing(id);
        // What was changed since it was opened counts.
        let now = here.then(|| self.written_now()).flatten();
        let Some(it) = now.or(self.unsent.get(id).cloned()) else { return };
        if self.voice.is_for_unsent(id) {
            self.leave_voice();
        }
        self.unsent.drop(id);
        if here {
            self.fresh_unsent();
        }
        if it.pending > 0 {
            // They still arrive, in case it is taken back.
            self.attached.insert(Some(id), Attached { files: Vec::new(), pending: it.pending });
        }
        self.put_away(Notice::Dropped(Dropped::New(Box::new(it), here)));
        self.save();
    }

    /// The same for what was written in a thread.
    pub fn discard_draft_of(&mut self, thread: ThreadId) {
        let (text, files) =
            (self.draft_of(Some(thread)).unwrap_or_default(), self.own_files(Some(thread)).to_vec());
        self.set_own_draft(thread, None);
        self.put_away(Notice::Dropped(Dropped::Of(thread, text, files)));
        self.save();
    }

    pub fn take_back(&mut self, dropped: Dropped) {
        match dropped {
            Dropped::New(mut it, here) => {
                let id = it.id;
                if let Some(late) = self.attached.remove(&Some(id)) {
                    it.files.extend(late.files);
                    it.pending = late.pending;
                }
                self.unsent.put(*it);
                if here {
                    self.open_unsent(id);
                }
            }
            Dropped::Of(thread, text, files) => {
                // What was written since is not lost for it.
                if self.has_unsent(thread) {
                    return;
                }
                let draft = (self.editing(text), Attached { files, pending: 0 });
                self.set_own_draft(thread, Some(draft));
            }
        }
        self.save();
    }

    /// Under which name an answer about what is attached here comes back, as another one may be written by then.
    pub fn attach_as(&self) -> Option<ThreadId> {
        self.takes_files().or(Some(self.unsent.writing))
    }

    /// Where it belongs now. `Err` if it is not in the field.
    pub fn attached_as(&mut self, name: Option<ThreadId>) -> Result<Option<ThreadId>, &mut Unsent> {
        let Some(id) = name.filter(|it| *it != self.unsent.writing) else { return Ok(None) };
        match self.unsent.kept.iter_mut().find(|it| it.id == id) {
            Some(it) => Err(it),
            None => Ok(Some(id)),
        }
    }

    pub fn kept_unsent(&self) -> Vec<Unsent> {
        let mut all = Drafts { kept: self.unsent.kept.clone(), ..Drafts::new(0) };
        if self.open.is_none() {
            all.drop(self.unsent.writing);
            if let Some(it) = self.written_now() {
                all.put(it);
            }
        }
        // No key is ever written down.
        all.kept.iter_mut().for_each(|it| it.keys = 0);
        all.kept.retain(|it| !it.is_empty());
        all.kept
    }

    pub fn remember_unsent(&mut self, kept: Vec<Unsent>, writing: Option<ThreadId>) {
        self.unsent.kept = kept;
        if let Some(it) = writing.and_then(|it| self.unsent.get(it)).cloned() {
            (self.project, self.free) = (it.project, it.free);
            self.take_up(it);
        }
    }
}

impl Unsent {
    /// The daemon has taken an image for it, or not.
    pub fn taken(&mut self, file: Option<Attachment>) {
        self.pending = self.pending.saturating_sub(1);
        self.files.extend(file.filter(|it| self.files.iter().all(|known| known.path != it.path)));
    }
}

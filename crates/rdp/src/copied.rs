//! Copy and paste between the two computers: text, pictures and files. What is copied here is only offered there, and
//! goes over once somebody pastes it. What is copied there comes right away, so that it can be pasted anywhere here. Only
//! files wait until they are fetched, as they may be large.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};

use ironrdp_client::rdp::RdpInputSender;
use ironrdp_cliprdr::backend::{ClipboardMessage, CliprdrBackend, CliprdrBackendFactory};
use ironrdp_cliprdr::pdu::{
    ClipboardFormat, ClipboardFormatId as Id, ClipboardFormatName, ClipboardGeneralCapabilityFlags as Flags,
    FileContentsFlags as Wanted, FileContentsRequest, FileContentsResponse, FileDescriptor,
    FormatDataRequest, FormatDataResponse, LockDataId, OwnedFormatDataResponse,
};
use ironrdp_cliprdr_format::bitmap::{dib_to_png, dibv5_to_png, png_to_cf_dib, png_to_cf_dibv5};
use tokio::sync::mpsc::UnboundedSender;

use crate::Seen;
use crate::files::{Found, Listing, Part};

/// More than a picture of the largest desktop takes. A longer answer would be kept in memory as it comes.
const LARGEST: usize = 128 * 1024 * 1024;
/// How many lists of files the other computer may keep, as the library sees it too.
const KEPT: usize = 100;
/// How long a part of a file may take. The library gives up on it a little earlier.
const PATIENCE: Duration = Duration::from_secs(90);
/// How often is said how much has come.
const PACE: Duration = Duration::from_millis(100);
/// Without a lock and from here on, the library ends the connection when it is asked for a file.
const HUGE: u64 = 0x8000_0000;

/// What somebody copied. Never written down, as it may be a password.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Copied {
    pub text: String,
    pub png: Option<Arc<[u8]>>,
    /// Where they are on this computer. With files, the rest does not matter.
    pub files: Vec<PathBuf>,
}

impl std::fmt::Debug for Copied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let png = self.png.as_ref().map(|it| it.len());
        f.debug_struct("Copied")
            .field("text", &self.text.len())
            .field("png", &png)
            .field("files", &self.files.len())
            .finish()
    }
}

impl Copied {
    fn is_empty(&self) -> bool {
        self.text.is_empty() && self.png.is_none()
    }

    /// As what it can be pasted there.
    fn formats(&self) -> Vec<ClipboardFormat> {
        let text = (!self.text.is_empty()).then_some(Id::CF_UNICODETEXT);
        let picture = self.png.is_some().then_some([Id::CF_DIBV5, Id::CF_DIB]);
        text.into_iter().chain(picture.into_iter().flatten()).map(ClipboardFormat::new).collect()
    }

    fn answer(&self, format: Id) -> OwnedFormatDataResponse {
        let picture = |turn: fn(&[u8]) -> Option<Vec<u8>>| self.png.as_deref().and_then(turn);
        let data = match format {
            Id::CF_UNICODETEXT if !self.text.is_empty() => {
                return OwnedFormatDataResponse::new_unicode_string(&with_returns(&self.text));
            }
            Id::CF_DIB => picture(|it| png_to_cf_dib(it).ok()),
            Id::CF_DIBV5 => picture(|it| png_to_cf_dibv5(it).ok()),
            _ => None,
        };
        data.map_or_else(OwnedFormatDataResponse::new_error, OwnedFormatDataResponse::new_data)
    }

    fn from_answer(format: Id, answer: &FormatDataResponse<'_>) -> Option<Self> {
        if answer.is_error() {
            return None;
        }
        let picture = |it: Vec<u8>| Self { png: Some(it.into()), ..Self::default() };
        let copied = match format {
            Id::CF_DIB => picture(dib_to_png(answer.data()).ok()?),
            Id::CF_DIBV5 => picture(dibv5_to_png(answer.data()).ok()?),
            _ => {
                let text = answer.to_unicode_string().ok()?;
                let text = if cfg!(windows) { with_returns(&text) } else { text.replace("\r\n", "\n") };
                Self { text, ..Self::default() }
            }
        };
        (!copied.is_empty()).then_some(copied)
    }
}

/// Text on a clipboard of Windows ends its lines in two characters.
fn with_returns(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

#[derive(Debug, Default)]
struct Held {
    /// The last that was copied here, or that came from there and was put on the clipboard here.
    here: Copied,
    /// The user wants two clipboards that know nothing of each other.
    is_apart: bool,
    /// Whether the other computer knows of it.
    is_offered: bool,
    /// Whether the other computer can hear of something new.
    is_ready: bool,
    /// What was asked for and has not come yet, `None` for a list of files.
    asked: VecDeque<Option<Id>>,
    /// The files of `here`.
    listing: Arc<Listing>,
    /// Counts what is copied on either side, so that files which take long to list do not replace something newer.
    turn: u64,
    /// Those that the other computer still reads from, by the number that it gave them.
    kept: HashMap<u32, Arc<Listing>>,
    /// What both can do with files, once they told each other.
    can: Option<Flags>,
    /// What was copied there and can be fetched.
    found: Option<Arc<Found>>,
    /// Counts the times that something is fetched. An older one stops.
    fetches: u64,
    /// The files that are fetched right now, with who waits for the next part and its number.
    fetched: Option<Arc<Found>>,
    waits: Option<(u32, Sender<Option<Vec<u8>>>)>,
    parts: u32,
}

impl Held {
    fn can_files(&self) -> bool {
        self.can.is_some_and(|it| it.contains(Flags::STREAM_FILECLIP_ENABLED))
    }

    /// Whoever waits for a part hears that none comes.
    fn stop(&mut self) {
        self.fetches += 1;
        (self.fetched, self.waits) = (None, None);
    }
}

/// What both clipboards hold, for whoever offers and for the channel.
#[derive(Clone, Debug, Default)]
pub struct Shelf(Arc<Mutex<Held>>);

impl Shelf {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn keep_apart(&self, is_apart: bool) {
        let mut held = self.held();
        held.is_apart = is_apart;
        if is_apart {
            held.turn += 1;
            (held.here, held.listing, held.found) = Default::default();
            held.kept.clear();
            held.stop();
        }
    }

    /// Takes what is on the clipboard here. The formats, if the other computer has to hear of them.
    fn take(&self, copied: Copied) -> Option<Vec<ClipboardFormat>> {
        let mut held = self.held();
        held.turn += 1;
        // The same again is nothing new, or it came from there. What cannot go over leaves things as they are there.
        if held.is_apart || copied.is_empty() || held.here == copied {
            return None;
        }
        (held.here, held.listing) = (copied, Arc::default());
        held.is_offered = held.is_ready;
        held.is_ready.then(|| held.here.formats())
    }

    /// The same for files, once it is known what there is. The same files may have changed since they were offered.
    fn list(&self, copied: Copied, listing: Listing, turn: u64) -> Option<Vec<FileDescriptor>> {
        let mut held = self.held();
        let is_known = held.here == copied && *held.listing == listing;
        if held.is_apart || held.turn != turn || is_known || listing.told.is_empty() {
            return None;
        }
        (held.here, held.listing) = (copied, Arc::new(listing));
        held.is_offered = held.is_ready;
        (held.is_ready && held.can_files()).then(|| held.listing.told.clone())
    }

    /// The files to offer once the channel is ready, if it is files.
    fn begin_with_files(&self) -> Option<Vec<FileDescriptor>> {
        let mut held = self.held();
        if held.listing.told.is_empty() || !held.can_files() {
            return None;
        }
        (held.is_ready, held.is_offered) = (true, true);
        Some(held.listing.told.clone())
    }

    /// What to say when the channel begins or is ready.
    fn begin(&self, is_ready: bool) -> Option<Vec<ClipboardFormat>> {
        let mut held = self.held();
        held.is_ready = is_ready;
        // The channel only opens once something was said, even if it is nothing.
        let is_due = !is_ready || !held.is_offered;
        held.is_offered = true;
        is_due.then(|| held.here.formats())
    }

    /// Of what was copied there, the one that is worth the most here.
    fn choose(&self, formats: &[ClipboardFormat]) -> Option<Id> {
        let mut held = self.held();
        held.found = None;
        // Without a lock, the files are gone with what was copied before.
        if held.fetched.as_ref().is_some_and(|it| it.lock.is_none()) {
            held.waits = None;
        }
        if held.is_apart {
            return None;
        }
        let wanted = [Id::CF_UNICODETEXT, Id::CF_DIBV5, Id::CF_DIB];
        let found = wanted.into_iter().find(|it| formats.iter().any(|format| format.id() == *it));
        let is_list = |it: &&ClipboardFormat| {
            it.name().is_some_and(|it| it.value() == ClipboardFormatName::FILE_LIST.value())
        };
        let files = || formats.iter().find(is_list).filter(|_| held.can_files()).map(ClipboardFormat::id);
        let id = found.or_else(files)?;
        held.turn += 1;
        held.asked.push_back(found);
        Some(id)
    }

    pub fn offer(&self, copied: Copied, to: &RdpInputSender) {
        if !copied.files.is_empty() {
            let turn = {
                let mut held = self.held();
                held.turn += 1;
                held.turn
            };
            let (shelf, to) = (self.clone(), to.clone());
            // A folder may hold thousands, on a slow drive.
            std::thread::spawn(move || {
                let listing = Listing::of(&copied.files);
                if let Some(files) = shelf.list(copied, listing, turn) {
                    say(&to, ClipboardMessage::SendInitiateFileCopy(files));
                }
            });
            return;
        }
        if let Some(formats) = self.take(copied) {
            say(to, ClipboardMessage::SendInitiateCopy(formats));
        }
    }
}

impl Shelf {
    /// Fetches the files that were copied there into this folder, which must not be there yet.
    pub fn fetch(&self, into: PathBuf, to: &RdpInputSender, came: &UnboundedSender<Seen>) {
        let (found, fetch) = {
            let mut held = self.held();
            let Some(found) = held.found.take() else {
                let _ = came.send(Seen::NotFetched("they are gone".into()));
                return;
            };
            held.stop();
            held.fetched = Some(Arc::clone(&found));
            (found, held.fetches)
        };
        let (shelf, to, came) = (self.clone(), to.clone(), came.clone());
        std::thread::spawn(move || {
            let done = shelf.fetch_all(&found, fetch, &into, &to, &came);
            let mut held = shelf.held();
            let is_wanted = held.fetches == fetch;
            if is_wanted {
                held.stop();
            }
            let seen = match done {
                Ok((copied, listing)) if is_wanted => {
                    // It is on both clipboards then, so it is not offered there again.
                    (held.here, held.listing) = (copied.clone(), Arc::new(listing));
                    held.turn += 1;
                    Seen::Copied(copied)
                }
                done => {
                    drop(held);
                    if let Err(error) = std::fs::remove_dir_all(&into) {
                        log::warn!("what was fetched of copied files stays: {error}");
                    }
                    // Whoever stopped it knows.
                    let Some(error) = done.err().filter(|_| is_wanted) else { return };
                    let _ = came.send(Seen::NotFetched(format!("{error:#}")));
                    return;
                }
            };
            drop(held);
            let _ = came.send(seen);
        });
    }

    fn fetch_all(
        &self,
        found: &Found,
        fetch: u64,
        into: &Path,
        to: &RdpInputSender,
        came: &UnboundedSender<Seen>,
    ) -> anyhow::Result<(Copied, Listing)> {
        std::fs::create_dir_all(into.parent().context("no folder")?)?;
        std::fs::create_dir(into)?;
        let mut told = Instant::now();
        let roots = found.fetch(
            into,
            |part| self.ask(found, part, fetch, to),
            |bytes| {
                if told.elapsed() >= PACE {
                    told = Instant::now();
                    let _ = came.send(Seen::Fetched(bytes));
                }
            },
        )?;
        let listing = Listing::of(&roots);
        Ok((Copied { files: roots, ..Copied::default() }, listing))
    }

    /// Asks the other computer for a part of a file, and waits for it.
    fn ask(&self, found: &Found, part: Part, fetch: u64, to: &RdpInputSender) -> anyhow::Result<Vec<u8>> {
        let (sender, answer) = channel();
        let stream_id = {
            let mut held = self.held();
            if held.fetches != fetch {
                bail!("stopped");
            }
            let is_huge = part.position.is_some_and(|it| it >= HUGE);
            if is_huge && !held.can.is_some_and(|it| it.contains(Flags::HUGE_FILE_SUPPORT_ENABLED)) {
                bail!("the other computer gives no files this large");
            }
            held.parts = held.parts.wrapping_add(1);
            held.waits = Some((held.parts, sender));
            held.parts
        };
        let flags = if part.position.is_some() { Wanted::RANGE } else { Wanted::SIZE };
        say(
            to,
            ClipboardMessage::SendFileContentsRequest(FileContentsRequest {
                stream_id,
                index: part.index,
                flags,
                position: part.position.unwrap_or_default(),
                requested_size: part.size,
                data_id: found.lock,
            }),
        );
        answer.recv_timeout(PATIENCE).ok().flatten().context("the other computer did not give it")
    }

    /// Stops fetching.
    pub fn stop(&self) {
        self.held().stop();
    }
}

fn say(to: &RdpInputSender, message: ClipboardMessage) {
    // Only fails once the desktop is over.
    let _ = to.send_clipboard(message);
}

/// Makes the end of the channel that is here.
pub struct Ends {
    pub shelf: Shelf,
    pub to: RdpInputSender,
    pub came: UnboundedSender<Seen>,
}

impl CliprdrBackendFactory for Ends {
    fn build_cliprdr_backend(&self) -> Box<dyn CliprdrBackend> {
        Box::new(End { shelf: self.shelf.clone(), to: self.to.clone(), came: self.came.clone() })
    }
}

#[derive(Debug)]
struct End {
    shelf: Shelf,
    to: RdpInputSender,
    came: UnboundedSender<Seen>,
}

impl Drop for End {
    fn drop(&mut self) {
        self.shelf.stop();
    }
}

ironrdp_core::impl_as_any!(End);

impl CliprdrBackend for End {
    fn max_message_size(&self) -> Option<usize> {
        Some(LARGEST)
    }

    fn temporary_directory(&self) -> &str {
        ".cliprdr"
    }

    fn client_capabilities(&self) -> Flags {
        Flags::STREAM_FILECLIP_ENABLED
            | Flags::FILECLIP_NO_FILE_PATHS
            | Flags::CAN_LOCK_CLIPDATA
            | Flags::HUGE_FILE_SUPPORT_ENABLED
    }

    fn on_process_negotiated_capabilities(&mut self, both: Flags) {
        self.shelf.held().can = Some(both);
    }

    fn on_request_format_list(&mut self) {
        if let Some(formats) = self.shelf.begin(false) {
            say(&self.to, ClipboardMessage::SendInitiateCopy(formats));
        }
    }

    fn on_ready(&mut self) {
        if let Some(files) = self.shelf.begin_with_files() {
            say(&self.to, ClipboardMessage::SendInitiateFileCopy(files));
        } else if let Some(formats) = self.shelf.begin(true) {
            say(&self.to, ClipboardMessage::SendInitiateCopy(formats));
        }
    }

    fn on_remote_copy(&mut self, formats: &[ClipboardFormat]) {
        let chosen = self.shelf.choose(formats);
        // Whatever could be fetched before is gone.
        let _ = self.came.send(Seen::Files(None));
        if let Some(format) = chosen {
            say(&self.to, ClipboardMessage::SendInitiatePaste(format));
        }
    }

    fn on_remote_file_list(&mut self, files: &[FileDescriptor], lock: Option<u32>) {
        let mut held = self.shelf.held();
        held.asked.pop_front();
        // Something newer is on its way already.
        if held.is_apart || !held.asked.is_empty() || files.is_empty() {
            return;
        }
        let found = Found { told: files.to_vec(), lock };
        let offer = found.offer();
        held.found = Some(Arc::new(found));
        drop(held);
        let _ = self.came.send(Seen::Files(Some(offer)));
    }

    fn on_outgoing_locks_cleared(&mut self, ids: &[LockDataId]) {
        let mut held = self.shelf.held();
        let is_gone = |it: &Option<Arc<Found>>| {
            it.as_ref().and_then(|it| it.lock).is_some_and(|lock| ids.iter().any(|it| it.0 == lock))
        };
        // The library ends the connection when it is asked for a file that is gone.
        if is_gone(&held.fetched) {
            held.waits = None;
        }
        if is_gone(&held.found) {
            held.found = None;
            drop(held);
            let _ = self.came.send(Seen::Files(None));
        }
    }

    fn on_format_data_request(&mut self, request: FormatDataRequest) {
        let (copied, to) = (self.shelf.held().here.clone(), self.to.clone());
        // A large picture takes a while, and the desktop goes on meanwhile.
        std::thread::spawn(move || say(&to, ClipboardMessage::SendFormatData(copied.answer(request.format))));
    }

    fn on_format_data_response(&mut self, answer: FormatDataResponse<'_>) {
        let (last, format) = {
            let mut held = self.shelf.held();
            let format = held.asked.pop_front();
            (held.asked.is_empty(), format)
        };
        // Something newer is on its way already.
        let Some(format) = format.flatten().filter(|_| last) else { return };
        let answer = FormatDataResponse::clone(&answer);
        let answer: OwnedFormatDataResponse = ironrdp_core::IntoOwned::into_owned(answer);
        let (shelf, came) = (self.shelf.clone(), self.came.clone());
        std::thread::spawn(move || {
            if let Some(copied) = Copied::from_answer(format, &answer) {
                let mut held = shelf.held();
                if held.is_apart {
                    return;
                }
                (held.here, held.listing) = (copied.clone(), Arc::default());
                drop(held);
                let _ = came.send(Seen::Copied(copied));
            }
        });
    }

    fn on_file_contents_request(&mut self, asked: FileContentsRequest) {
        let listing = {
            let held = self.shelf.held();
            match asked.data_id {
                Some(id) => held.kept.get(&id).cloned().unwrap_or_default(),
                None => Arc::clone(&held.listing),
            }
        };
        let to = self.to.clone();
        std::thread::spawn(move || {
            say(&to, ClipboardMessage::SendFileContentsResponse(listing.answer(&asked)))
        });
    }

    fn on_file_contents_response(&mut self, answer: FileContentsResponse<'_>) {
        let waits = self.shelf.held().waits.take_if(|it| it.0 == answer.stream_id());
        if let Some((_, waits)) = waits {
            let _ = waits.send((!answer.is_error()).then(|| answer.data().to_vec()));
        }
    }

    fn on_lock(&mut self, id: LockDataId) {
        let mut held = self.shelf.held();
        if held.kept.len() < KEPT {
            let listing = Arc::clone(&held.listing);
            held.kept.insert(id.0, listing);
        }
    }

    fn on_unlock(&mut self, id: LockDataId) {
        self.shelf.held().kept.remove(&id.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(it: &str) -> Copied {
        Copied { text: it.into(), ..Copied::default() }
    }

    fn ids(formats: Option<Vec<ClipboardFormat>>) -> Option<Vec<Id>> {
        formats.map(|it| it.iter().map(ClipboardFormat::id).collect())
    }

    #[test]
    fn it_is_offered_once_the_channel_is_ready_and_only_if_it_is_new() {
        let shelf = Shelf::default();
        assert_eq!(shelf.take(text("early")), None, "nobody would hear it");
        assert_eq!(ids(shelf.begin(false)), Some(vec![Id::CF_UNICODETEXT]));
        assert_eq!(shelf.begin(true), None, "it was said already");
        assert_eq!(shelf.take(text("early")), None);
        assert_eq!(shelf.take(Copied::default()), None);
        assert_eq!(ids(shelf.take(text("late"))), Some(vec![Id::CF_UNICODETEXT]));
        // What was copied in between is said once it can be.
        shelf.begin(false);
        shelf.take(text("between"));
        assert_eq!(ids(shelf.begin(true)), Some(vec![Id::CF_UNICODETEXT]));
        assert_eq!(ids(Shelf::default().begin(false)), Some(vec![]), "the channel waits for it");
    }

    #[test]
    fn nothing_goes_over_while_they_are_kept_apart() {
        let shelf = Shelf::default();
        shelf.begin(true);
        shelf.take(text("before"));
        shelf.keep_apart(true);
        assert_eq!(shelf.take(text("secret")), None);
        assert!(shelf.held().here.answer(Id::CF_UNICODETEXT).is_error(), "nor what was offered before");
        assert_eq!(shelf.choose(&[ClipboardFormat::new(Id::CF_UNICODETEXT)]), None);
        shelf.keep_apart(false);
        assert_eq!(ids(shelf.take(text("again"))), Some(vec![Id::CF_UNICODETEXT]));
    }

    #[test]
    fn files_are_offered_once_and_again_when_they_changed() {
        let from = tempfile::tempdir().unwrap();
        let file = from.path().join("a.txt");
        std::fs::write(&file, "one").unwrap();
        let copied = || Copied { files: vec![file.clone()], ..Copied::default() };
        let listed = || Listing::of(std::slice::from_ref(&file));
        let shelf = Shelf::default();
        assert_eq!(shelf.list(copied(), listed(), 0), None, "nobody would hear it");
        assert!(shelf.begin_with_files().is_none(), "the other computer takes none");
        shelf.held().can = Some(Flags::STREAM_FILECLIP_ENABLED);
        assert_eq!(shelf.begin_with_files().map(|it| it.len()), Some(1));
        assert_eq!(shelf.list(copied(), listed(), 0), None);
        std::fs::write(&file, "three").unwrap();
        assert_eq!(shelf.list(copied(), listed(), 0).unwrap()[0].file_size, Some(5));
        // Something newer was copied while the files were listed.
        shelf.take(text("newer"));
        std::fs::write(&file, "seventeen").unwrap();
        assert_eq!(shelf.list(copied(), listed(), 0), None);
        assert!(shelf.held().listing.told.is_empty(), "and the files can no longer be read there");
    }

    #[test]
    fn files_are_only_asked_for_if_there_is_nothing_better() {
        let files = ClipboardFormat::new(Id::new(0xc0aa)).with_name(ClipboardFormatName::FILE_LIST);
        let text = ClipboardFormat::new(Id::CF_UNICODETEXT);
        let shelf = Shelf::default();
        assert_eq!(shelf.choose(std::slice::from_ref(&files)), None, "the other computer gives none");
        shelf.held().can = Some(Flags::STREAM_FILECLIP_ENABLED);
        assert_eq!(shelf.choose(std::slice::from_ref(&files)), Some(files.id()));
        assert_eq!(shelf.choose(&[files, text]), Some(Id::CF_UNICODETEXT));
        assert_eq!(shelf.held().asked, [None, Some(Id::CF_UNICODETEXT)]);
    }

    #[test]
    fn whoever_waits_for_a_file_hears_that_none_comes() {
        let shelf = Shelf::default();
        let (sender, answer) = channel::<Option<Vec<u8>>>();
        shelf.held().waits = Some((1, sender));
        shelf.keep_apart(true);
        assert!(answer.recv().is_err());
    }

    #[test]
    fn text_goes_over_and_back() {
        let line_end = if cfg!(windows) { "\r\n" } else { "\n" };
        let answer = text("Grüße\nan 🐧\r\n").answer(Id::CF_UNICODETEXT);
        assert_eq!(answer.to_unicode_string().unwrap(), "Grüße\r\nan 🐧\r\n");
        let back = Copied::from_answer(Id::CF_UNICODETEXT, &answer).unwrap();
        assert_eq!(back.text, format!("Grüße{line_end}an 🐧{line_end}"));
        assert!(text("a").answer(Id::CF_DIB).is_error());
        assert_eq!(Copied::from_answer(Id::CF_UNICODETEXT, &FormatDataResponse::new_error()), None);
    }

    #[test]
    fn pictures_go_over_and_back() {
        let pixels =
            image::RgbaImage::from_fn(3, 2, |x, y| image::Rgba([x as u8 * 80, y as u8 * 90, 7, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        pixels.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let copied = Copied { png: Some(png.into_inner().into()), ..Copied::default() };
        assert_eq!(ids(Some(copied.formats())), Some(vec![Id::CF_DIBV5, Id::CF_DIB]));
        for format in [Id::CF_DIBV5, Id::CF_DIB] {
            let back = Copied::from_answer(format, &copied.answer(format)).unwrap();
            assert_eq!(image::load_from_memory(&back.png.unwrap()).unwrap().to_rgba8(), pixels);
        }
    }

    #[test]
    fn what_was_copied_is_not_written_down() {
        assert!(!format!("{:?}", text("s3cret")).contains("s3cret"));
    }
}

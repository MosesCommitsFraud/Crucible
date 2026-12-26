//! Copy and paste between the two computers: text and pictures. What is copied here is only offered there, and goes over
//! once somebody pastes it. What is copied there comes right away, so that it can be pasted anywhere here.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ironrdp_client::rdp::RdpInputSender;
use ironrdp_cliprdr::backend::{ClipboardMessage, CliprdrBackend, CliprdrBackendFactory};
use ironrdp_cliprdr::pdu::{
    ClipboardFormat, ClipboardFormatId as Id, ClipboardGeneralCapabilityFlags as Flags, FileContentsRequest,
    FileContentsResponse, FormatDataRequest, FormatDataResponse, LockDataId, OwnedFormatDataResponse,
};
use ironrdp_cliprdr_format::bitmap::{dib_to_png, dibv5_to_png, png_to_cf_dib, png_to_cf_dibv5};
use tokio::sync::mpsc::UnboundedSender;

/// More than a picture of the largest desktop takes. A longer answer would be kept in memory as it comes.
const LARGEST: usize = 128 * 1024 * 1024;

/// What somebody copied. Never written down, as it may be a password.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Copied {
    pub text: String,
    pub png: Option<Arc<[u8]>>,
}

impl std::fmt::Debug for Copied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let png = self.png.as_ref().map(|it| it.len());
        f.debug_struct("Copied").field("text", &self.text.len()).field("png", &png).finish()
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
                Self { text, png: None }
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
    /// What was asked for and has not come yet.
    asked: VecDeque<Id>,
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
            held.here = Copied::default();
        }
    }

    /// Takes what is on the clipboard here. The formats, if the other computer has to hear of them.
    fn take(&self, copied: Copied) -> Option<Vec<ClipboardFormat>> {
        let mut held = self.held();
        // The same again is nothing new, or it came from there. What cannot go over leaves things as they are there.
        if held.is_apart || copied.is_empty() || held.here == copied {
            return None;
        }
        held.here = copied;
        held.is_offered = held.is_ready;
        held.is_ready.then(|| held.here.formats())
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
        let wanted = [Id::CF_UNICODETEXT, Id::CF_DIBV5, Id::CF_DIB];
        let found = wanted.into_iter().find(|it| formats.iter().any(|format| format.id() == *it))?;
        let mut held = self.held();
        if held.is_apart {
            return None;
        }
        held.asked.push_back(found);
        Some(found)
    }

    pub fn offer(&self, copied: Copied, to: &RdpInputSender) {
        if let Some(formats) = self.take(copied) {
            say(to, ClipboardMessage::SendInitiateCopy(formats));
        }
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
    pub came: UnboundedSender<Copied>,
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
    came: UnboundedSender<Copied>,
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
        Flags::empty()
    }

    fn on_process_negotiated_capabilities(&mut self, _: Flags) {}

    fn on_request_format_list(&mut self) {
        if let Some(formats) = self.shelf.begin(false) {
            say(&self.to, ClipboardMessage::SendInitiateCopy(formats));
        }
    }

    fn on_ready(&mut self) {
        if let Some(formats) = self.shelf.begin(true) {
            say(&self.to, ClipboardMessage::SendInitiateCopy(formats));
        }
    }

    fn on_remote_copy(&mut self, formats: &[ClipboardFormat]) {
        if let Some(format) = self.shelf.choose(formats) {
            say(&self.to, ClipboardMessage::SendInitiatePaste(format));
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
        let Some(format) = format.filter(|_| last) else { return };
        let answer = FormatDataResponse::clone(&answer);
        let answer: OwnedFormatDataResponse = ironrdp_core::IntoOwned::into_owned(answer);
        let (shelf, came) = (self.shelf.clone(), self.came.clone());
        std::thread::spawn(move || {
            if let Some(copied) = Copied::from_answer(format, &answer) {
                let mut held = shelf.held();
                if held.is_apart {
                    return;
                }
                held.here = copied.clone();
                drop(held);
                let _ = came.send(copied);
            }
        });
    }

    // Files are not offered, so nobody asks for them.
    fn on_file_contents_request(&mut self, _: FileContentsRequest) {}
    fn on_file_contents_response(&mut self, _: FileContentsResponse<'_>) {}
    fn on_lock(&mut self, _: LockDataId) {}
    fn on_unlock(&mut self, _: LockDataId) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(it: &str) -> Copied {
        Copied { text: it.into(), png: None }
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

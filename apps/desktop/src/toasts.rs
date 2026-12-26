//! What the window itself says at its top right for a few seconds, about threads other than the open one and about
//! what the user began. The stack and its measures are those of T3 Code, see tools/licenses.toml.

use std::time::Duration;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{ProjectId, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{
    Color, El, Icon, Key, KeyEvent, LiveRegion, Spring, TextStyle, Transition, Tx, col, el, icon, row, text,
};
use rune_kit::headless::{ToastEntry, ToastEvent, ToastPage, ToastStack};

use crate::app::App;
use crate::guides::Run;
use crate::info;
use crate::making::{Copying, Ended, Kind as Made, name_of};
use crate::notices::{Told, Why};

pub type Toasts = ToastStack<Toast>;

#[derive(Clone, Debug, PartialEq)]
pub enum Toast {
    Thread(Told),
    Words { title: String, about: Option<String>, tone: Tone },
    Guide { run: Run, tone: Tone },
    Copy { copying: Copying, ended: Ended },
}

/// How something ended that no thread is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Good,
    /// Stays until the user closes it.
    Warning,
}

/// How long one stays, in seconds. The time stands still while the pointer is on them or the window is not used.
const STAYS: f64 = 5.0;
/// The same for what was copied.
const STAYS_SHORT: f64 = 2.5;
/// The same for one that leads to a new project.
const STAYS_LONG: f64 = 8.0;
/// How many are seen, the ones behind the first by what they stand out below it.
const SHOWN: usize = 3;
const WIDTH: f32 = 360.0;
/// From the edge of the window.
const INSET: f32 = 12.0;
/// Between two of an open stack, and what one of a closed stack stands out.
const APART: f32 = 12.0;
/// What each one of a closed stack is smaller than the one in front of it.
const SHRINKS: f32 = 0.1;
const EDGE: f32 = 1.0;
/// Before its sign, above and below, and behind what closes it.
const PAD: [f32; 3] = [12.0, 10.0, 8.0];
/// Between its parts.
const GAP: f32 = 8.0;
const TITLE: TextStyle = font::LINE_MEDIUM;
const ABOUT: TextStyle = font::LINE;

impl App {
    fn seconds(&self) -> f64 {
        std::time::Duration::from_millis((self.clock)()).as_secs_f64()
    }

    pub fn show_toast(&mut self, told: Told) {
        let now = self.seconds();
        // One thread has one at a time.
        let key = told.thread.to_string();
        self.toasts.step(ToastEvent::Shown { key, options: Toast::Thread(told), secs: Some(STAYS), now });
    }

    pub fn say(&mut self, title: String, about: Option<String>, tone: Tone) {
        let now = self.seconds();
        let secs = (tone == Tone::Good).then_some(STAYS);
        let options = Toast::Words { title: title.clone(), about, tone };
        self.toasts.step(ToastEvent::Shown { key: title, options, secs, now });
    }

    /// Stays until the user closes it. One about something else leaves it there.
    pub fn say_until_closed(&mut self, title: String, about: String) {
        let now = self.seconds();
        let key = format!("{title}\n{about}");
        let options = Toast::Words { title, about: Some(about), tone: Tone::Warning };
        self.toasts.step(ToastEvent::Shown { key, options, secs: None, now });
    }

    /// Says what was copied by keys or from the palette, where nothing else shows it. One takes the place of the other.
    pub fn say_copied(&mut self, title: &str, about: String) {
        let options = Toast::Words { title: title.to_owned(), about: Some(about), tone: Tone::Good };
        let (key, now) = ("copied".to_owned(), self.seconds());
        self.toasts.step(ToastEvent::Shown { key, options, secs: Some(STAYS_SHORT), now });
    }

    /// Something went well that the user may not see where it happened.
    pub fn say_done(&mut self, title: &str, name: &str) {
        self.say(title.replacen("{}", name, 1), None, Tone::Good);
    }

    /// Says what came of a guide that the user does not look at.
    pub fn say_of_guide(&mut self, run: Run, tone: Tone) {
        let now = self.seconds();
        let key = format!("guide-{}-{}", run.project, run.number);
        let secs = (tone == Tone::Good).then_some(STAYS);
        self.toasts.step(ToastEvent::Shown { key, options: Toast::Guide { run, tone }, secs, now });
    }

    /// Says how a copy of a repository ended. One that is not there stays until the user closes it.
    pub fn say_of_copy(&mut self, copying: Copying, ended: Ended) {
        let now = self.seconds();
        let key = format!("copy-{}", copying.folder);
        let secs = matches!(ended, Ended::There(_)).then_some(STAYS_LONG);
        self.toasts.step(ToastEvent::Shown { key, options: Toast::Copy { copying, ended }, secs, now });
    }

    fn close_toast(&mut self, id: u64) {
        let now = self.seconds();
        self.toasts.step(ToastEvent::Dismissed { id: Some(id), now });
    }

    fn point_at_toasts(&mut self, inside: bool) {
        let now = self.seconds();
        let event = if inside { ToastEvent::PointerOver { now } } else { ToastEvent::PointerLeft { now } };
        self.toasts.step(event);
    }

    pub fn hold_toasts(&mut self, seen: bool) {
        let page = if seen { ToastPage::Shown } else { ToastPage::Hidden };
        let now = self.seconds();
        self.toasts.step(ToastEvent::Page { page, now });
    }

    /// Takes away those whose time is over or whose thread is in front of the user by now. Says whether any was.
    pub fn keep_toasts(&mut self, tx: &mut Tx) -> bool {
        let before = self.toasts.entries().len();
        if before == 0 {
            return false;
        }
        let now = self.seconds();
        let over = |it: &&ToastEntry<Toast>| {
            let Toast::Thread(Told { thread, why, .. }) = it.options else { return false };
            // One that has just begun is not known yet, and whoever began it is told in any case.
            let begins = why == Why::Started;
            let there = self.settings.notices.inside && self.state.threads.contains_key(&thread);
            self.sees(thread) || !(begins || there)
        };
        let over: Vec<u64> = self.toasts.entries().iter().filter(over).map(|it| it.id).collect();
        for id in over {
            self.toasts.step(ToastEvent::Dismissed { id: Some(id), now });
        }
        self.toasts.step(ToastEvent::Tick { now });
        if let Some(due) = self.toasts.next_due() {
            tx.wake_after(Duration::from_secs_f64((due - now).max(0.0)));
        }
        self.toasts.entries().len() != before
    }
}

fn sign(why: Why, look: &Look) -> (&'static Icon, Color) {
    let t = &look.theme.t;
    match why {
        Why::Done | Why::Started => (&icons::CIRCLE_CHECK, t.success),
        Why::Permission => (&icons::SHIELD_QUESTION_MARK, t.warning),
        Why::Question => (&icons::MESSAGE_CIRCLE_QUESTION_MARK, t.info),
        Why::Limit => (&icons::CIRCLE_ALERT, t.warning),
        Why::Failed | Why::Interrupted => (&icons::CIRCLE_ALERT, t.destructive),
    }
}

/// `wide` is how wide the window is.
pub fn stack(app: &App, look: &Look, wide: f32, layer: &mut Vec<El>) {
    let entries = app.toasts.entries();
    if entries.is_empty() {
        return;
    }
    let open = app.toasts.stack().expanded();
    let width = WIDTH.min(wide - 2.0 * INSET);
    // The card with what there is to know about the thread stays free.
    let beside = info::is_beside(app) && !app.beside() && app.page.is_none();
    let card = if beside { size::INFO + size::INFO_GAP } else { 0.0 };
    let mut toasts = Vec::with_capacity(SHOWN);
    let (mut below, mut first) = (0.0, [0.0; 2]);
    for (at, entry) in entries.iter().rev().take(SHOWN).enumerate() {
        let (content, own) = content(entry, look, width);
        if at == 0 {
            first = own;
        }
        let deep = at as f32;
        let (own, top, scale) = if open {
            (own, below, 1.0)
        } else {
            // It shrinks about its middle, and only its lower edge is to stand out.
            let shrinks = deep * SHRINKS;
            (first, deep * APART + shrinks * first[1] / 2.0, 1.0 - shrinks)
        };
        below = if open { below + own[1] + APART } else { first[1] + deep * APART };
        // Those behind the first say and do nothing until the stack opens.
        let behind = !open && at > 0;
        let content = content.opacity(if behind { 0.0 } else { 1.0 });
        let toast = surface(entry.id, look, own).absolute(width - own[0], top);
        let toast = toast.scale(scale).child(content);
        toasts.push(if behind { toast.inert() } else { toast });
    }
    // The first one lies above the others.
    toasts.reverse();
    let high = if open { below - APART } else { below };
    layer.push(
        col()
            .key("toasts")
            .role("region")
            .label(look.texts.notices)
            .absolute((wide - INSET - width - card).max(INSET), size::BAR + INSET)
            .size(width, high)
            .motion(Spring::new(0.5, 0.0))
            .on_hover_change(|app: &mut App, inside, _: &mut Tx| app.point_at_toasts(inside))
            .on_focus_within_change(|app: &mut App, inside, _: &mut Tx| app.point_at_toasts(inside))
            .children(toasts),
    );
}

fn surface(id: u64, look: &Look, [width, high]: [f32; 2]) -> El {
    let (kit, t) = (&look.theme.kit, &look.theme.t);
    let glass = kit.metrics.popup_backdrop;
    let (blur, share) = glass.map_or((0.0, 1.0), |it| (it.sigma, it.fill_alpha));
    let there = Transition::offset(WIDTH + INSET, 0.0).combined(Transition::opacity());
    let face = el()
        .key(format!("toast-{id}"))
        .role("status")
        .live_region(LiveRegion::Polite)
        .size(width, high)
        .radius(size::POPUP_RADIUS)
        .fill(t.popover.alpha(t.popover.a * share))
        .backdrop_blur(blur)
        .border(EDGE, t.border)
        .transition(there)
        .on_key(move |app: &mut App, key: &KeyEvent, _: &mut Tx| {
            let closes = key.key == Key::Escape;
            if closes {
                app.close_toast(id);
            }
            closes
        });
    kit.elevate(face, &kit.elevation.floating)
}

/// Where its button goes.
#[derive(Clone)]
enum Leads {
    Thread(ThreadId),
    Guide(ProjectId, u64),
    Project(ProjectId),
    /// The same copy once more.
    Again(Copying),
}

/// What one says, and how wide and how high it is with that.
fn content(entry: &ToastEntry<Toast>, look: &Look, width: f32) -> (El, [f32; 2]) {
    let (texts, t) = (look.texts, &look.theme.t);
    let of = |tone: Tone| match tone {
        Tone::Good => (&icons::CIRCLE_CHECK, t.success),
        Tone::Warning => (&icons::ALERT_TRIANGLE, t.warning),
    };
    let (said, name, (glyph, ink), leads) = match &entry.options {
        Toast::Thread(Told { thread, title, why }) => {
            // The one that was just written has no name yet, and needs none here.
            let name = match title.as_str() {
                "" if *why == Why::Started => "",
                "" => texts.new_thread,
                title => title,
            };
            let leads = (texts.open_thread, Leads::Thread(*thread));
            (why.text(texts).to_owned(), name.to_owned(), sign(*why, look), Some(leads))
        }
        Toast::Words { title, about, tone } => {
            (title.clone(), about.clone().unwrap_or_default(), of(*tone), None)
        }
        Toast::Guide { run, tone } => {
            let (said, name) = run.said(*tone == Tone::Warning, texts);
            (
                said.to_owned(),
                name,
                of(*tone),
                Some((texts.open_guide, Leads::Guide(run.project, run.number))),
            )
        }
        Toast::Copy { copying, ended } => {
            let name = name_of(Made::Clone, &copying.address).unwrap_or_else(|| copying.address.clone());
            let again = (texts.retry, Leads::Again(copying.clone()));
            let there = copying.folder.clone();
            let (said, about, sign, leads) = match ended {
                Ended::There(project) => {
                    let open = (texts.open_project, Leads::Project(*project));
                    (texts.copy_there, there, of(Tone::Good), open)
                }
                Ended::Stopped => (texts.copy_stopped, there, (&icons::INFO, t.info), again),
                Ended::Failed(why) => {
                    (texts.copy_failed, why.clone(), (&icons::CIRCLE_ALERT, t.destructive), again)
                }
            };
            (said.replacen("{}", &name, 1), about, sign, Some(leads))
        }
    };
    let id = entry.id;
    /// Around the words of the button, and how wide the one that closes is.
    const BUTTON: f32 = 16.0 + 2.0;
    const CLOSE: f32 = 24.0;
    let one_line = |it: &str, style: TextStyle| rune::text::measure(it, &[], style, None).0.ceil();
    let taken = leads.as_ref().map_or(0.0, |it| GAP + one_line(it.0, font::LINE_MEDIUM) + BUTTON);
    let [left, top, right] = PAD;
    let around = 2.0 * EDGE + left + size::ICON + GAP + taken + GAP + CLOSE + right;
    // Only that something went well is as wide as its words.
    let short = name.is_empty() && leads.is_none() && ink == t.success;
    let width = if short { width.min(around + one_line(&said, TITLE)) } else { width };
    let act = leads.map(|(words, leads)| {
        let open = move |app: &mut App, _: &mut Tx| {
            app.close_toast(id);
            match leads.clone() {
                Leads::Thread(thread) => app.open_told(thread),
                Leads::Project(project) => app.new_thread(Some(project)),
                Leads::Again(it) => app.make(Some(it.address), it.folder, None),
                Leads::Guide(project, number) => app.open_guide(project, number),
            }
        };
        // Neither button makes a single line higher than its words do.
        Button::new(words).kind(Kind::Main).size(Size::Xs).build(look, open).key("open").my(-3.0)
    });
    let close = Button::sign(&icons::X, texts.dismiss_notice).kind(Kind::GhostMuted).size(Size::Xs);
    let close = close.build(look, move |app: &mut App| app.close_toast(id)).key("close").my(-3.0);
    let words = width - around;
    let lines = |it: &str, style: TextStyle| rune::text::measure(it, &[], style, Some(words)).1.ceil();
    let below = if name.is_empty() { 0.0 } else { 2.0 + lines(&name, ABOUT) };
    let high = lines(&said, TITLE) + below;
    let sign = icon(glyph, size::ICON).color(ink).a11y_hidden();
    let title = text(said).key("title").font(TITLE).color(t.foreground).wrap().wrap_anywhere();
    let about = (!name.is_empty())
        .then(|| text(name).key("about").font(ABOUT).color(t.muted_foreground).wrap().wrap_anywhere());
    let content = row()
        .key("content")
        .size(width - 2.0 * EDGE, high + 2.0 * top)
        .pl(left)
        .py(top)
        .pr(right)
        .gap(GAP)
        .items_start()
        .child(row().key("sign").h(18.0).center_y().child(sign))
        .child(col().key("said").w(words).gap(2.0).child(title).children(about))
        .children(act)
        .child(close);
    (content, [width, high + 2.0 * (top + EDGE)])
}

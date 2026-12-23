//! What the window shows and what it does with a press.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use rune::{
    Color, Cursor, Cx, El, FileDialogOptions, Icon, IntoTextStr, Live, TextStyle, Tx, col, el, icon, row,
    spacer, text,
};

use super::mark::LETTERS;
use super::metal::{Metal, Mood, SHADER};
use super::texts::{Texts, fill};
use super::work::{News, Plan, Runs, Source, Step};

pub const SIZE: (f32, f32) = (880.0, 520.0);
pub const BAR: f32 = 36.0;
/// How wide the buttons of the window are.
const CONTROL: f32 = 46.0;
/// Around the words, and how wide they are.
const EDGE: f32 = 44.0;
const WIDE: f32 = 316.0;
/// Where the sign turns.
const MIDDLE: [f32; 2] = [622.0, 266.0];

const INK: u32 = 0xf5f0ec;
const QUIET: u32 = 0xada49e;
const FAINT: u32 = 0x857c76;
const DARK: u32 = 0x1d1816;
const WARM: u32 = 0xf3a27c;

const TITLE: TextStyle = TextStyle::new(24.0, 600.0).lh(31.0);
const NUMBER: TextStyle = TextStyle { features: "'tnum' 1", ..TextStyle::new(56.0, 500.0).lh(60.0) };
const PLAIN: TextStyle = TextStyle::new(14.0, 400.0).lh(21.0);
const STRONG: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0);
const SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(17.0);

static TICK: Icon = Icon {
    name: "setup-tick",
    view: 24.0,
    body: r#"<path d="M5 12.8 L10 17.5 L19.5 7" fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

static LESS: Icon = Icon {
    name: "setup-minimize",
    view: 16.0,
    body: r#"<path d="M3 8.5 H13" fill="none" stroke="currentColor" stroke-width="1"/>"#,
};
static CLOSE: Icon = Icon {
    name: "setup-close",
    view: 16.0,
    body: r#"<path d="M3.5 3.5 L12.5 12.5 M12.5 3.5 L3.5 12.5" fill="none" stroke="currentColor" stroke-width="1"/>"#,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Ready,
    Works,
    Done,
    Failed(String),
}

pub struct Setup {
    source: Source,
    texts: &'static Texts,
    plan: Plan,
    folder: PathBuf,
    /// Whether it lies there already, which decides the folder.
    is_there: bool,
    runs: Runs,
    desktop: bool,
    is_on_desktop: bool,
    pub phase: Phase,
    /// Why Crucible did not open.
    trouble: Option<String>,
    news: Option<Receiver<News>>,
    step: Step,
    /// When the work began.
    since: Option<f64>,
    has_ended: bool,
    is_near: bool,
    metal: Metal,
    /// What the number says, and the bar below it.
    percent: u8,
    bar: Live<f32>,
}

impl Setup {
    pub fn new(source: Source, texts: &'static Texts) -> Self {
        let (mut plan, mut folder, mut is_there, mut is_on_desktop) =
            (Plan::New, PathBuf::from(r"C:\Programs\Crucible"), false, false);
        match &source {
            Source::Package(package) => {
                let there = package.installed();
                plan = package.plan();
                is_there = there.is_some();
                folder = there.unwrap_or_else(|| package.usual_folder());
                is_on_desktop = package.is_on_desktop();
            }
            Source::Played(played) => plan = played.clone(),
            Source::Broken => {}
        }
        let broken = matches!(source, Source::Broken);
        let phase = if broken { Phase::Failed(texts.broken.to_owned()) } else { Phase::Ready };
        let mut setup = Self {
            source,
            texts,
            plan,
            folder,
            is_there,
            runs: Runs::Nothing,
            // Nobody gets one with an update that they had taken away.
            desktop: !is_there && !is_on_desktop,
            is_on_desktop,
            phase,
            trouble: None,
            news: None,
            step: Step::Checking,
            since: None,
            has_ended: false,
            is_near: false,
            metal: Metal::new(),
            percent: 0,
            bar: Live::new(0.0),
        };
        setup.look();
        setup
    }

    /// Whether Crucible has to be closed for this.
    fn look(&mut self) {
        if let Source::Package(package) = &self.source {
            self.runs = package.runs_in(&self.folder);
        }
    }

    /// What the large button does.
    pub fn go_on(&mut self, tx: &mut Tx) {
        match self.phase {
            Phase::Ready => {
                self.phase = Phase::Works;
                self.step = Step::Checking;
                self.since = None;
                self.has_ended = false;
                self.percent = 0;
                self.news = Some(self.source.start(self.folder.clone(), self.desktop));
            }
            Phase::Works => {}
            Phase::Done => self.open(tx),
            Phase::Failed(_) if matches!(self.source, Source::Broken) => tx.quit(),
            Phase::Failed(_) => {
                self.phase = Phase::Ready;
                self.metal = Metal::new();
                self.look();
            }
        }
    }

    fn open(&mut self, tx: &mut Tx) {
        if let Source::Package(package) = &self.source
            && let Err(why) = package.open(&self.folder)
        {
            self.trouble = Some(why);
            return;
        }
        tx.quit();
    }

    fn choose(&mut self, tx: &mut Tx) {
        let from = self.folder.ancestors().skip(1).find(|it| it.is_dir()).map(ToOwned::to_owned);
        let options =
            FileDialogOptions { title: self.texts.choose.to_owned(), directory: from, ..Default::default() };
        tx.open_folder(options, |setup: &mut Self, picked, _| {
            let Ok(Some(picked)) = picked else { return };
            setup.folder = match &setup.source {
                Source::Package(package) => package.folder_in(&picked),
                _ => picked.join("Crucible"),
            };
            setup.look();
        });
    }

    /// Before every frame. True if the words change.
    pub fn tick(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let before = (self.phase.clone(), self.percent, std::mem::discriminant(&self.step));
        while let Some(news) = self.news.as_ref().and_then(|it| it.try_recv().ok()) {
            match news {
                News::At(step) => self.step = step,
                News::Ended(ended) => {
                    self.news = None;
                    match ended {
                        Ok(()) => self.has_ended = true,
                        Err(why) => self.phase = Phase::Failed(why),
                    }
                }
            }
        }
        let since = *self.since.get_or_insert(clock);
        self.metal.mood = match self.phase {
            Phase::Ready if self.is_near => Mood::Eager,
            Phase::Ready => Mood::Waits,
            Phase::Works if self.has_ended => Mood::Pours(1.0),
            Phase::Works => Mood::Pours(self.step.share((clock - since) as f32)),
            Phase::Done => Mood::Full,
            Phase::Failed(_) => Mood::Cold,
        };
        self.metal.step(clock);
        if self.phase == Phase::Works {
            let share = self.metal.share();
            self.percent = (share * 100.0) as u8;
            self.bar.set(share);
            if self.has_ended && self.metal.is_full() {
                self.phase = Phase::Done;
                tx.request_poll();
            }
        }
        // Where the picture stands still, nothing else asks for the next frame.
        tx.wake_after(Duration::from_millis(16));
        before != (self.phase.clone(), self.percent, std::mem::discriminant(&self.step))
    }
}

pub fn view(setup: &Setup, cx: &mut Cx<Setup>) -> El {
    cx.press_on_return();
    let texts = setup.texts;
    let name = row()
        .key("name")
        .gap(10.0)
        .role("heading")
        .label(format!("Crucible {}", setup.source.version()))
        .child(
            el().size(136.0, 30.0).child(icon(&*LETTERS, 136.0).color(Color::srgb(INK)).absolute(0.0, 0.0)),
        )
        .child(text(setup.source.version().to_owned()).font(SMALL).color(Color::srgb(FAINT)).mt(12.0));
    let page = match &setup.phase {
        Phase::Ready => ready(setup),
        Phase::Works => works(setup),
        Phase::Done => {
            let (words, ink) = match &setup.trouble {
                Some(why) => (format!("{} {why}", texts.not_opened), WARM),
                None => (texts.found_in.to_owned(), QUIET),
            };
            said(texts.ready, col().child(paragraph(words, ink))).child(spacer()).child(large(texts.open))
        }
        Phase::Failed(why) => {
            let broken = matches!(setup.source, Source::Broken);
            let before = (!broken).then(|| paragraph(texts.failed_why, QUIET));
            // So that a long path goes on in the next line.
            let why = paragraph(why.replace('\\', "\\\u{200b}"), INK).max_lines(7);
            said(texts.failed, col().gap(8.0).children(before).child(why))
                .child(spacer())
                .child(large(if broken { texts.close } else { texts.back }))
        }
    };
    let words = col()
        .absolute(EDGE, 60.0)
        .size(WIDE, SIZE.1 - 60.0 - EDGE)
        .child(name)
        .child(page.grow(1.0).mt(34.0));
    let still = cx.is_reduced_motion();
    setup.metal.is_ready.set(cx.is_shader_ready(&SHADER));
    // The ground of the picture, until that is there.
    el().size(SIZE.0, SIZE.1)
        .gradient(Color::srgb(0x161413), Color::srgb(0x0d0c0c))
        .child(setup.metal.picture(SIZE, MIDDLE, still))
        .child(el().key("bar").absolute(0.0, 0.0).size(SIZE.0, BAR).window_drag())
        .child(controls(setup))
        .child(words)
}

/// The window's own buttons, without the one that makes it larger, since it stays as large as it is.
fn controls(setup: &Setup) -> El {
    let button = |glyph: &'static Icon, said: &'static str, on: Color| {
        row()
            .key(said)
            .size(CONTROL, BAR)
            .center()
            .hover_fill(on)
            .hover_group()
            .role("button")
            .label(said)
            .child(icon(glyph, 16.0).color(Color::srgb(QUIET)).group_color(Color::WHITE).a11y_hidden())
    };
    let less = button(&LESS, setup.texts.minimize, Color::WHITE.alpha(0.10));
    let close = button(&CLOSE, setup.texts.close, Color::srgb(0xc42b1c));
    let close = if setup.phase == Phase::Works { close.opacity(0.35).disabled(true) } else { close };
    row()
        .key("controls")
        .absolute(SIZE.0 - 2.0 * CONTROL, 0.0)
        .child(less.on_press(|_: &mut Setup, tx: &mut Tx| tx.minimize()))
        .child(close.on_press(|_: &mut Setup, tx: &mut Tx| tx.quit()))
}

fn paragraph(words: impl IntoTextStr, ink: u32) -> El {
    text(words).font(PLAIN).color(Color::srgb(ink)).w(WIDE).wrap()
}

/// A page: what it is about, and more about that.
fn said(title: impl IntoTextStr, more: El) -> El {
    let title = text(title).key("title").font(TITLE).color(Color::srgb(INK)).w(WIDE).wrap().role("heading");
    col().w(WIDE).gap(10.0).child(title).child(more.key("more"))
}

fn ready(setup: &Setup) -> El {
    let texts = setup.texts;
    let to = setup.source.version();
    let page = match &setup.plan {
        Plan::New => said(texts.about, el()),
        Plan::Update(from) => {
            let from = from.as_ref().map(|it| fill(texts.update_from, &[it]) + " ").unwrap_or_default();
            said(fill(texts.update_to, &[to]), paragraph(from + texts.kept, QUIET))
        }
        Plan::Again => {
            let words = format!("{} {}", fill(texts.same, &[to]), texts.kept);
            said(texts.again_title, paragraph(words, QUIET))
        }
        Plan::Back(from) => said(texts.older_title, paragraph(fill(texts.older, &[from, to]), QUIET)),
    };
    let does = match &setup.plan {
        Plan::New => texts.install,
        Plan::Update(_) => texts.update,
        Plan::Again => texts.again,
        Plan::Back(_) => texts.older_button,
    };
    let closes = match setup.runs {
        Runs::Nothing => None,
        Runs::Window => Some(texts.running),
        Runs::Agents => Some(texts.stops),
    };
    let running =
        closes.map(|it| text(it).key("running").font(SMALL).color(Color::srgb(WARM)).w(WIDE).wrap().mb(16.0));
    let desktop = (!setup.is_on_desktop).then(|| desktop(setup).key("desktop").mb(20.0));
    page.child(spacer()).children(running).child(folder(setup).mb(10.0)).children(desktop).child(large(does))
}

fn folder(setup: &Setup) -> El {
    let texts = setup.texts;
    let path = setup.folder.to_string_lossy().into_owned();
    let change = (!setup.is_there).then(|| {
        row()
            .key("change")
            .h(28.0)
            .px(11.0)
            .center()
            .radius(7.0)
            .fill(Color::WHITE.alpha(0.05))
            .border(1.0, Color::WHITE.alpha(0.14))
            .hover_fill(Color::WHITE.alpha(0.11))
            .role("button")
            .label(texts.change)
            .cursor(Cursor::Pointer)
            .child(text(texts.change).font(SMALL).color(Color::srgb(INK)).a11y_hidden())
            .on_press(Setup::choose)
    });
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(text(texts.folder).font(SMALL).color(Color::srgb(FAINT)))
        .child(
            text(path.clone())
                .font(SMALL)
                .color(Color::srgb(QUIET))
                .truncate_middle()
                .help_when_truncated(path),
        );
    row().key("folder").w(WIDE).gap(16.0).items_end().child(words).children(change)
}

fn desktop(setup: &Setup) -> El {
    let on = setup.desktop;
    let tick = on.then(|| icon(&TICK, 12.0).color(Color::srgb(DARK)));
    let square = row()
        .size(16.0, 16.0)
        .center()
        .radius(4.0)
        .fill(if on { Color::srgb(INK) } else { Color::WHITE.alpha(0.05) })
        .border(1.0, if on { Color::srgb(INK) } else { Color::WHITE.alpha(0.28) })
        .children(tick);
    row()
        .h(28.0)
        .gap(10.0)
        .center_y()
        .self_start()
        .role("checkbox")
        .label(setup.texts.desktop)
        .checked(on)
        .cursor(Cursor::Pointer)
        .on_press(|setup: &mut Setup, _: &mut Tx| setup.desktop = !setup.desktop)
        .child(square)
        .child(text(setup.texts.desktop).font(PLAIN).color(Color::srgb(QUIET)).a11y_hidden())
}

/// The one thing to do. The metal hears of a pointer that comes near.
fn large(words: &'static str) -> El {
    row()
        .key("go")
        .w(WIDE)
        .h(44.0)
        .center()
        .radius(10.0)
        .fill(Color::srgb(INK))
        .hover_fill(Color::WHITE)
        .press_scale(0.985)
        .role("button")
        .label(words)
        .cursor(Cursor::Pointer)
        .on_hover_change(|setup: &mut Setup, inside, _| setup.is_near = inside)
        .on_press(Setup::go_on)
        .child(text(words).font(STRONG).color(Color::srgb(DARK)).a11y_hidden())
}

fn works(setup: &Setup) -> El {
    let texts = setup.texts;
    let number = fill(texts.percent, &[&setup.percent.to_string()]);
    let step = match setup.step {
        _ if setup.has_ended => texts.placing,
        Step::Checking => texts.checking,
        Step::Unpacking(_) => texts.unpacking,
        Step::Placing => texts.placing,
    };
    let bar = el()
        .w(WIDE)
        .h(3.0)
        .radius(1.5)
        .fill(Color::WHITE.alpha(0.10))
        .role("progressbar")
        .label(step)
        .live_range_value(&setup.bar)
        .child(
            el().h(3.0).w(WIDE).radius(1.5).fill(Color::srgb(INK)).origin(0.0, 0.5).live_w_frac(&setup.bar),
        );
    col()
        .w(WIDE)
        .child(text(number).key("number").font(NUMBER).color(Color::srgb(INK)).a11y_hidden())
        .child(text(step).key("step").font(PLAIN).color(Color::srgb(QUIET)).mt(6.0))
        .child(spacer())
        .child(bar.key("progress"))
}

#[cfg(feature = "stills")]
type Scene = (&'static str, fn(&mut Setup));

/// Moments of it to look at: `cargo run -p crucible-setup --features stills -- --snap out.png --scene half --at 4`.
#[cfg(feature = "stills")]
pub const SCENES: &[Scene] = &[
    ("new", |_| {}),
    ("near", |it| it.is_near = true),
    ("update", |it| {
        (it.plan, it.is_there, it.runs) = (Plan::Update(Some("0.0.9".into())), true, Runs::Window)
    }),
    ("again", |it| (it.plan, it.is_there) = (Plan::Again, true)),
    ("back", |it| (it.plan, it.is_there) = (Plan::Back("0.9.0".into()), true)),
    ("early", |it| (it.phase, it.step) = (Phase::Works, Step::Unpacking(0.0))),
    ("half", |it| (it.phase, it.step) = (Phase::Works, Step::Unpacking(0.5))),
    ("late", |it| (it.phase, it.step) = (Phase::Works, Step::Placing)),
    ("done", |it| (it.phase, it.has_ended) = (Phase::Works, true)),
    ("failed", |it| {
        it.metal.run_to(0.55);
        it.phase = Phase::Failed("running Crucible processes did not exit".into());
    }),
    ("broken", |it| {
        it.source = Source::Broken;
        it.phase = Phase::Failed(it.texts.broken.into());
    }),
];

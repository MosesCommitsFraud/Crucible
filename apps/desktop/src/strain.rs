//! Tells that a computer agents work on is short of memory, of room or of processors: a sign at the foot of the
//! sidebar with what that means. The user puts it away for a while or until it is over. When it is told and the words
//! follow T3 Code, see THIRD_PARTY_NOTICES.md.

use std::time::Duration;

use crucible_kit::{Look, Texts, separator};
use crucible_proto::strain::Need;
use crucible_proto::{Day, Later, Load, Time};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover};
use serde::{Deserialize, Serialize};

use crate::app::{App, Connection};
use crate::handing::Home;
use crate::others::Reach;
use crate::snooze::wakes;
use crate::storage::bytes;

/// How often the computers are asked. The daemon sees a new warning in one that comes after a longer pause.
const AGAIN: Time = 60_000;
const HOUR: Time = 60 * 60_000;
const WIDTH: f32 = 320.0;
/// The same as the ways beside it.
const SIDE: f32 = 32.0;

/// A warning that the user put away.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hidden {
    home: Option<String>,
    need: Need,
    since: Time,
    /// Or else until it is over.
    until: Option<Time>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Until {
    Over,
    Hour,
    Tomorrow,
}

#[derive(Default)]
pub struct Strains {
    pub hidden: Vec<Hidden>,
    pub open: bool,
    asked: Option<Time>,
}

/// A computer with a warning, and what of it the user did not put away.
pub struct Strained<'a> {
    home: Home,
    load: &'a Load,
    needs: Vec<Need>,
}

impl App {
    /// Asks every computer in reach what it is short of. Wakes the window for the next time.
    pub fn watch_strain(&mut self, now: Time, tx: &mut Tx) {
        let Some(link) = self.link.as_ref().filter(|_| self.connection == Connection::Connected) else {
            return;
        };
        let asked = self.strains.asked.filter(|it| now.saturating_sub(*it) < AGAIN);
        if asked.is_none() {
            link.load();
            for other in self.others.all.iter().filter(|it| it.reach == Reach::Connected) {
                link.load_of(&other.address);
            }
            self.strains.asked = Some(now);
        }
        let next = asked.unwrap_or(now) + AGAIN;
        tx.wake_after(Duration::from_millis(next.saturating_sub(now).max(1)));
    }

    /// What was said before a computer went out of reach is no warning any more.
    pub fn strained(&self) -> Vec<Strained<'_>> {
        let here = self.machine.load.as_ref().filter(|_| self.connection == Connection::Connected);
        let others = self.others.all.iter().filter(|it| it.reach == Reach::Connected);
        let others = others.filter_map(|it| Some((Some(it.address.clone()), it.load.as_ref()?)));
        let now = (self.clock)();
        let all = here.map(|it| (None, it)).into_iter().chain(others);
        let all = all.map(|(home, load)| {
            let hidden = |need: Need, since: Time| {
                self.strains.hidden.iter().any(|it| {
                    it.home.as_deref() == home.as_deref()
                        && it.need == need
                        && it.until.map_or(it.since == since, |until| now < until)
                })
            };
            let needs = load.strain.since.iter().filter(|(need, since)| !hidden(**need, **since));
            Strained { needs: needs.map(|it| *it.0).collect(), home, load }
        });
        all.filter(|it| !it.needs.is_empty()).collect()
    }

    /// Puts away what is shown now.
    pub fn hide_strain(&mut self, until: Until) {
        let now = (self.clock)();
        let until = match until {
            Until::Over => None,
            Until::Hour => Some(now + HOUR),
            Until::Tomorrow => wakes(Later::At(Day::Tomorrow, 9 * 60), now),
        };
        let new: Vec<Hidden> = self
            .strained()
            .iter()
            .flat_map(|it| {
                it.needs.iter().map(|need| Hidden {
                    home: it.home.as_deref().map(str::to_owned),
                    need: *need,
                    since: it.load.strain.since.get(need).copied().unwrap_or_default(),
                    until,
                })
            })
            .collect();
        let same = |a: &Hidden, b: &Hidden| a.home == b.home && a.need == b.need;
        self.strains
            .hidden
            .retain(|it| it.until.is_none_or(|it| now < it) && !new.iter().any(|new| same(it, new)));
        self.strains.hidden.extend(new);
        self.strains.open = false;
    }
}

fn title(need: Need, name: Option<&str>, texts: &Texts) -> String {
    let (own, of) = match need {
        Need::Memory => (texts.short_of_memory, texts.short_of_memory_on),
        Need::Disk => (texts.short_of_room, texts.short_of_room_on),
        Need::Cpu => (texts.overloaded, texts.overloaded_on),
        Need::Io => (texts.waits_for_drive, texts.waits_for_drive_on),
    };
    name.map_or_else(|| own.to_owned(), |it| of.replacen("{}", it, 1))
}

/// What it means. How much room is left is only said of one computer.
fn meaning(need: Need, load: Option<&Load>, texts: &Texts) -> String {
    match (need, load) {
        (Need::Memory, _) => texts.memory_means.to_owned(),
        (Need::Disk, Some(load)) => texts.room_means_of.replacen("{}", &bytes(load.disk_free, texts), 1),
        (Need::Disk, None) => texts.room_means.to_owned(),
        (Need::Cpu, _) => texts.waits_for_cpu.to_owned(),
        (Need::Io, _) => texts.waits_for_io.to_owned(),
    }
}

/// All of it in one line.
fn summary(app: &App, all: &[Strained<'_>], texts: &Texts) -> String {
    if let [only] = all {
        return title(only.needs[0], Some(&app.name_of(&only.home)), texts);
    }
    let first = all[0].needs[0];
    let said = match first {
        _ if all.iter().any(|it| it.needs[0] != first) => texts.computers_strained,
        Need::Memory => texts.computers_short_of_memory,
        Need::Disk => texts.computers_short_of_room,
        Need::Cpu => texts.computers_overloaded,
        Need::Io => texts.computers_wait,
    };
    said.replacen("{}", &all.len().to_string(), 1)
}

/// The sign beside the ways, while there is something to say.
pub fn sign(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let all = app.strained();
    if all.is_empty() {
        return None;
    }
    let said = summary(app, &all, texts);
    let open = app.strains.open;
    let trigger = row()
        .key("strain")
        .size(SIDE, SIDE)
        .center()
        .radius(size::CONTROL_RADIUS)
        .hover(t.row_hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.clone())
        .help(said.clone())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(icon(&icons::TRIANGLE_ALERT, size::ICON).color(t.warning_foreground).a11y_hidden())
        .expanded(open);
    let trigger = if open { trigger.fill(t.row_hover) } else { trigger };
    let mut popover = Popover::new("strain")
        .trigger(trigger.on_press(|app: &mut App| app.strains.open = !app.strains.open))
        .label(said)
        .open(open)
        .placement(Placement::TopEnd)
        .boundary(crate::view::BELOW_BAR)
        .padding(0.0)
        .width(WIDTH)
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            key.key == Key::Escape && std::mem::take(&mut app.strains.open)
        })
        .on_close(|app: &mut App| app.strains.open = false);
    if open {
        popover = popover.child(body(app, &all, look));
    }
    Some(popover.build(&look.theme.kit, layer))
}

fn body(app: &App, all: &[Strained<'_>], look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let small = |said: String| text(said).font(font::TINY).color(t.muted_foreground).wrap();
    let one = |need: Need, name: Option<&str>, load: Option<&Load>| {
        let said =
            text(title(need, name, texts)).key("title").font(font::UI_MEDIUM).color(t.foreground).wrap();
        let means = small(meaning(need, load, texts)).key("means").max_w(256.0);
        col().key(format!("{need:?}").to_lowercase()).w_full().gap(4.0).child(said).child(means)
    };
    let mut body = col().key("strain").w_full().px(12.0).py(8.0).gap(12.0);
    if let [only] = all {
        let name = app.name_of(&only.home);
        body = body.children(only.needs.iter().map(|it| one(*it, Some(&name), Some(only.load))));
    } else {
        // Each problem is explained once, and then each computer has its own.
        let needs = Need::ALL.into_iter().filter(|need| all.iter().any(|it| it.needs.contains(need)));
        let needs: Vec<Need> = needs.collect();
        body = body.children(needs.iter().map(|it| one(*it, None, None)));
        body = body.children(all.iter().map(|it| {
            let name = app.name_of(&it.home);
            let key = format!("of-{}", it.home.as_deref().unwrap_or("here"));
            let own: Vec<_> = it.needs.iter().map(|it| title(*it, None, texts)).collect();
            let own = (needs.len() > 1).then(|| small(own.join(" · ")).key("needs"));
            let name = text(name).key("name").font(font::SMALL_MEDIUM).color(t.foreground).truncate();
            let about = col().w_full().gap(2.0).child(name).children(own);
            col().key(key).w_full().gap(8.0).child(separator(look)).child(about)
        }));
    }
    let offer = |key: &str, glyph: &'static Icon, name: &str, until: Until| {
        row()
            .key(key.to_owned())
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .radius(size::SMALL_RADIUS)
            .hover(t.row_hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(name.to_owned())
            .focusable(true)
            .focus_ring(2.0, 0.0, look.focus)
            .on_press(move |app: &mut App| app.hide_strain(until))
            .child(icon(glyph, 14.0).color(t.muted_foreground).a11y_hidden())
            .child(text(name.to_owned()).font(font::SMALL_MEDIUM).color(t.foreground))
    };
    let title = text(texts.hide_warning).key("hide").font(font::SMALL).color(t.muted_foreground);
    let offers = col()
        .key("offers")
        .w_full()
        .child(offer("over", &icons::CIRCLE_CHECK, texts.until_over, Until::Over))
        .child(offer("hour", &icons::CLOCK, texts.for_an_hour, Until::Hour))
        .child(offer("tomorrow", &icons::CALENDAR_CLOCK, texts.until_tomorrow, Until::Tomorrow));
    let end = col().w_full().gap(4.0).child(title).child(row().w_full().mx(-8.0).child(offers));
    body.child(col().key("away").w_full().gap(8.0).child(separator(look)).child(end))
}

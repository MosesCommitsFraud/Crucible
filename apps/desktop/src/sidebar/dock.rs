//! The line at the foot of the sidebar: what was put away, and what is left of each subscription.

use crucible_kit::Look;
use crucible_proto::Limit;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, icon, row, text};

use super::ends;
use crate::app::App;
use crate::emblem;
use crate::overview::{self, Shelf};
use crate::settings::Page;
use crate::usage::{limits, provider_name, span};

const HIGH: f32 = 28.0;
const PAD: f32 = 8.0;
const GAP: f32 = 6.0;
const SIGN: f32 = 14.0;
const APART: f32 = 2.0;
/// About what a letter takes. It only decides whether there is room for words.
const LETTER: f32 = 7.0;
/// What a subscription takes at most.
pub const LEVEL: f32 = 2.0 * PAD + SIGN + GAP + 5.0 * LETTER;

/// A shelf that holds something.
struct Put {
    shelf: Shelf,
    key: &'static str,
    glyph: &'static Icon,
    name: &'static str,
    count: usize,
    open: bool,
}

impl Put {
    fn wide(&self, named: bool) -> f32 {
        let letters = self.count.to_string().len() + if named { self.name.chars().count() } else { 0 };
        2.0 * PAD + SIGN + GAP + if named { GAP } else { 0.0 } + letters as f32 * LETTER
    }
}

fn put_away(app: &App, look: &Look) -> Vec<Put> {
    // What is searched for takes the place of the list, shelves and all.
    if !app.list.search.text.trim().is_empty() {
        return Vec::new();
    }
    let (list, texts) = (&app.list, look.texts);
    let all = [
        (Shelf::Settled, "settled", &icons::CIRCLE_CHECK, texts.settled, list.settled),
        (Shelf::Snoozed, "snoozed", &icons::ALARM_CLOCK, texts.snoozed, list.snoozed),
    ];
    let all = all.into_iter().map(|(shelf, key, glyph, name, open)| Put {
        shelf,
        key,
        glyph,
        name,
        count: overview::threads(app, shelf).len(),
        open,
    });
    all.filter(|it| it.count > 0).collect()
}

/// The shelves and how wide they are. They have their names where `room` is enough for all of them.
pub fn shelves(app: &App, room: f32, look: &Look) -> (Vec<El>, f32) {
    let all = put_away(app, look);
    let wide = |named| all.iter().map(|it| it.wide(named)).sum::<f32>();
    let named = wide(true) <= room;
    // A gap, so that two that are open do not touch.
    let apart = all.len().saturating_sub(1) as f32 * APART;
    let drawn =
        all.iter().enumerate().map(|(at, it)| shelf(it, named, look).ml(if at > 0 { APART } else { 0.0 }));
    (drawn.collect(), wide(named) + apart)
}

fn shelf(put: &Put, named: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let ink = |it: El| {
        let color = if put.open { t.sidebar_foreground } else { t.sidebar_muted };
        it.color(color).group_color(t.sidebar_foreground).a11y_hidden()
    };
    let (kind, key) = (put.shelf, put.key);
    let label = format!("{}, {}", put.name, put.count);
    let button = pressable(label, look)
        .key(key)
        .expanded(put.open)
        .child(ink(icon(put.glyph, SIGN)))
        .children(named.then(|| ink(text(put.name).font(font::SMALL_MEDIUM))))
        .child(ink(text(put.count.to_string()).font(font::even(font::SMALL))).key("count"));
    let button = if put.open { button.fill(t.sidebar_control) } else { button };
    let button = if named { button } else { button.help(put.name) };
    button.on_press(move |app: &mut App, tx: &mut Tx| {
        if app.turn_shelf(kind) {
            tx.scroll_into_view_in("column", key);
        }
    })
}

/// What is left of each subscription, those with the least first, as many as `room` has place for. The one a warning
/// speaks of is not said twice.
pub fn levels(app: &App, room: f32, look: &Look) -> Vec<El> {
    let (texts, now, used) = (look.texts, (app.clock)(), app.settings.shows_used);
    let warned = ends::warned(app, look);
    let mut all: Vec<_> = app
        .accounts
        .iter()
        .filter(|it| !it.missing && warned.as_ref() != Some(&it.id))
        .filter_map(|it| {
            let limits = app.limits_at(None, &it.id);
            let least = least(&limits, now)?.clone();
            Some((it, limits, limits::left(&least, now), least))
        })
        .collect();
    all.sort_by(|a, b| a.2.total_cmp(&b.2));
    all.truncate((room / LEVEL).max(0.0) as usize);
    let ground = look.theme.t.sidebar;
    let level = |(account, limits, _, least): (&crucible_proto::Account, Vec<Limit>, f64, Limit)| {
        let name = if emblem::told_apart(app, account) {
            account.name.clone()
        } else {
            provider_name(&account.provider, look)
        };
        let words = if used { texts.percent_used } else { texts.percent_left };
        let line = |it: &Limit| {
            let left = limits::shown(limits::left(it, now), used).round();
            let again = it.resets.filter(|it| *it > now).map(|it| format!(" · {}", span(it - now, texts)));
            let words = words.replacen("{}", &left.to_string(), 1);
            format!("{}: {words}{}", limits::named(it, texts), again.unwrap_or_default())
        };
        let known = limits.iter().filter(|it| is_known(it)).map(line);
        let help = std::iter::once(name).chain(known).collect::<Vec<_>>().join("\n");
        let (percent, tone) = limits::remaining(&least, used, now, look);
        let t = &look.theme.t;
        let percent = text(percent).key("percent").font(font::even(font::SMALL));
        let percent = match tone {
            Some(it) => percent.color(it),
            None => percent.color(t.sidebar_muted).group_color(t.sidebar_foreground),
        };
        pressable(help.replace('\n', ". "), look)
            .key(format!("level-{}", account.id))
            .help(help)
            .child(emblem::account_sign(app, account, ground, look, SIGN))
            .child(percent.a11y_hidden())
            .on_press(|app: &mut App| app.show_page(Page::Usage))
    };
    all.into_iter().map(level).collect()
}

fn is_known(limit: &Limit) -> bool {
    limit.used.is_some() || limit.reached
}

/// The window with the least left. One for some models alone stops no others, so it counts only without any other.
fn least(limits: &[Limit], now: crucible_proto::Time) -> Option<&Limit> {
    // No model has an empty name, so only the windows for all of them are left.
    limits::limit_for(limits, "").or_else(|| {
        let known = limits.iter().filter(|it| is_known(it));
        known.min_by(|a, b| limits::left(a, now).total_cmp(&limits::left(b, now)))
    })
}

fn pressable(label: String, look: &Look) -> El {
    row()
        .h(HIGH)
        .px(PAD)
        .gap(GAP)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.t.row_hover)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
}

impl App {
    /// Shows what lies on a shelf or hides it again, and says whether it is shown now.
    pub fn turn_shelf(&mut self, shelf: Shelf) -> bool {
        let open = match shelf {
            Shelf::Snoozed => &mut self.list.snoozed,
            Shelf::Settled => &mut self.list.settled,
            Shelf::Active | Shelf::Archived => return false,
        };
        *open = !*open;
        *open
    }
}
